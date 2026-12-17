//! Separate a retraction of the statement just read from a note explaining
//! why the previous version was wrong.

fn starts(text: &str, prefixes: &str) -> bool {
    prefixes.split('|').any(|s| text.starts_with(s))
}

/// A later sentence can refer to a fact without repeating its owner.
/// A demonstrative, a change of state, or another mention of the value
/// leaves the combined account unresolved. A new subject can stand alone.
pub(super) fn supersedes(text: &str) -> bool {
    if qualified(text)
        || starts(
            text,
            concat!(
                "this |that |these |those |it |it's |that’s |actually |however |instead |now |",
                "esto |eso |aquello |este |esta |esa |ese |en realidad |sin embargo |ahora |",
                "ce |ceci |cela |ça |c'est |c’est |cette |cet |ces |en fait |finalement |en revanche |maintenant |",
                "das |dies |dieser |diese |dieses |inzwischen |stattdessen |allerdings |jetzt |",
                "isso |isto |aquilo |essa |esse |na verdade |agora |",
                "ini |itu |sebenarnya |sekarang |sebaliknya |",
                "これ|それ|この|その|実は|代わりに|現在|今は|",
                "这|這|那|其实|其實|后来|後來|现在|現在|改为|改為|改在|",
                "이 |그 |이것|그것|사실은|대신|지금|",
                "นี่|นั่น|ตอนนี้|ภายหลัง|ที่จริง"
            ),
        )
    {
        return true;
    }
    // Check whole words in spaced writing systems. The temporal and
    // locative nouns are deliberately conservative even in affirmations.
    const VALUES: &str = "date dates day time times hours schedule address place location venue
        fecha fechas hora horario día dirección lugar sitio sede
        jour heure heures horaire horaires adresse lieu endroit salle
        datum tag uhr uhrzeit termin zeiten adresse ort standort
        data dia horas horário endereço local sítio
        tarikh hari masa waktu jadual alamat tempat lokasi";
    const STATUS: &str =
        "correction mistake incorrect closed discontinued withdrawn cancelled canceled
        proposed provisional tentative guess outdated expired stopped ended
        cambió corregido cerró cerrado cerrada suspendido suspendida provisional pendiente
        fermé fermée fermeture déplacé annulé annulée provisoire arrêté arrêtée
        geschlossen eingestellt vorläufig offen beendet unsicher
        fechou fechado fechada encerrado encerrada corrigido ditutup berpindah sementara";
    text.split(|c: char| !c.is_alphabetic())
        .filter(|word| !word.is_empty())
        .any(|word| {
            VALUES
                .split_ascii_whitespace()
                .chain(STATUS.split_ascii_whitespace())
                .any(|s| s == word)
        })
        || [
            "no longer",
            "ya no ",
            "ne fait plus",
            "nicht mehr",
            "não mais",
            "tidak lagi",
            "日付",
            "日時",
            "時間",
            "時刻",
            "場所",
            "会場",
            "未確定",
            "仮の",
            "閉店",
            "閉鎖",
            "休業",
            "廃止",
            "日期",
            "时间",
            "時間",
            "地点",
            "地點",
            "地址",
            "场地",
            "場地",
            "另行",
            "作废",
            "作廢",
            "关门",
            "關門",
            "停业",
            "停業",
            "倒闭",
            "倒閉",
            "不再",
            "歇业",
            "歇業",
            "날짜",
            "시간",
            "시각",
            "장소",
            "주소",
            "바뀌",
            "바뀐",
            "폐업",
            "문을 닫",
            "중단",
            "วันที่",
            "เวลา",
            "สถานที่",
            "ที่อยู่",
            "ปิดกิจการ",
            "ปิดถาวร",
            "เลิกกิจการ",
        ]
        .iter()
        .any(|s| text.contains(s))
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
        || statement.split(|c: char| !c.is_alphabetic()).any(|word| {
            matches!(
                word,
                "unconfirmed"
                    | "unverified"
                    | "uncertain"
                    | "untrue"
                    | "false"
                    | "falso"
                    | "falsa"
                    | "incierto"
                    | "incierta"
                    | "pendiente"
                    | "jamás"
                    | "faux"
                    | "fausse"
                    | "incertaine"
                    | "non"
                    | "aucun"
                    | "aucune"
                    | "falsch"
                    | "unklar"
                    | "ungewiss"
                    | "unbestätigt"
                    | "kein"
                    | "keine"
                    | "não"
                    | "incerto"
                    | "incerta"
                    | "talvez"
                    | "nenhum"
                    | "nenhuma"
                    | "mungkin"
                    | "jika"
                    | "kalau"
                    | "tidak"
                    | "bukan"
                    | "belum"
                    | "atau"
            )
        })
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
