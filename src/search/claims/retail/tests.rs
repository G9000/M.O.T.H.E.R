use super::super::{TERMS, check};

#[test]
fn the_days_of_a_sale_cannot_hide_another_place_or_condition() {
    let q = "What time does Mira's chocolate stall open?";
    for (title, text) in [
        (
            "Mira's chocolate stand",
            "Mira sells chocolate at the market on Saturdays and Sundays. The stand opens at nine am.",
        ),
        (
            "Puesto de chocolate de Mira",
            "Mira vende chocolate en el mercado cada martes. El puesto abre a las nueve.",
        ),
        (
            "Miraのチョコレート屋台",
            "Miraは毎週土曜日と日曜日市場でチョコレートを売っています。屋台は午前九時に開きます。",
        ),
        (
            "Mira的巧克力摊位",
            "Mira每星期二在市场卖巧克力。摊位上午九点开门。",
        ),
        (
            "Mira의 초콜릿 노점",
            "Mira는 매주 월요일 시장에서 초콜릿을 판다. 노점은 오전 아홉 시에 문을 연다.",
        ),
        (
            "แผงช็อกโกแลตของMira",
            "Miraขายช็อกโกแลตที่ตลาดทุกวันพุธและวันศุกร์ แผงเปิดเวลาเก้าโมงเช้า",
        ),
    ] {
        assert_eq!(
            check(TERMS, q, title, text),
            Some((0, text.len(), "opening_hours")),
            "{text}"
        );
        assert!(check(TERMS, &q.replace("open", "close"), title, text).is_none());
        assert!(check(TERMS, &q.replace("stall", "shop"), title, text).is_none());
    }
    for end in [
        " on Tuesday or Thursday",
        " every Monday if possible",
        " on holidays",
        " and the airport",
    ] {
        let text = format!("Mira sells chocolate at the market{end}. The stand opens at nine.");
        assert!(
            check(TERMS, q, "Mira's chocolate stand", &text).is_none(),
            "{text}"
        );
    }
}

#[test]
fn the_original_business_and_product_are_both_required_for_hours() {
    let examples = [
        (
            "What time does Mira's ice cream stall open?",
            "Mira's ice cream stall",
            "Mira sells ice cream at the market. The stall is open from seven am to two pm.",
        ),
        (
            "¿A qué hora abre el puesto de helado de Mira?",
            "Puesto de helado de Mira",
            "Mira vende helado en el mercado. El puesto abre de siete a ocho.",
        ),
        (
            "À quelle heure ouvre le stand de crème glacée de Mira ?",
            "Stand de crème glacée de Mira",
            "Mira vend de la crème glacée au marché. Le stand est ouvert de neuf heures à onze heures.",
        ),
        (
            "Um wie viel Uhr öffnet der Speiseeisstand von Mira?",
            "Speiseeisstand von Mira",
            "Mira verkauft Speiseeis auf dem Markt. Der Stand ist von 08:00 bis 17:00 geöffnet.",
        ),
        (
            "A que horas abre a banca de sorvete de Mira?",
            "Banca de sorvete de Mira",
            "Mira vende sorvete no mercado. A banca abre das oito às dez.",
        ),
        (
            "Miraのアイスクリーム屋台は何時に開きますか？",
            "Miraのアイスクリーム屋台",
            "Miraは市場でアイスクリームを売っています。屋台は午前七時から午後二時まで営業しています。",
        ),
        (
            "Mira的冰淇淋摊位几点开门？",
            "Mira的冰淇淋摊位",
            "Mira在市场卖冰淇淋。摊位从上午八点到下午五点营业。",
        ),
        (
            "Mira의 아이스크림 노점은 몇 시에 열어?",
            "Mira의 아이스크림 노점",
            "Mira는 시장에서 아이스크림을 판다. 노점은 오전 여덟 시부터 오후 세 시까지 영업합니다.",
        ),
        (
            "Pukul berapa gerai aiskrim milik Mira dibuka?",
            "Gerai aiskrim milik Mira",
            "Mira menjual aiskrim di pasar. Gerai dibuka dari pukul tujuh pagi hingga pukul tiga petang.",
        ),
        (
            "แผงไอศกรีมของMiraเปิดกี่โมง",
            "แผงไอศกรีมของMira",
            "Miraขายไอศกรีมที่ตลาด แผงเปิดตั้งแต่เก้าโมงเช้าจนถึงสี่โมงเย็น",
        ),
    ];
    for (q, ..) in examples {
        for (_, title, text) in examples {
            assert_eq!(
                check(TERMS, q, title, text),
                Some((0, text.len(), "opening_hours")),
                "{q} {text}"
            );
            assert_eq!(
                check(
                    TERMS,
                    "What time does Mira's ice cream stall close?",
                    title,
                    text
                ),
                Some((0, text.len(), "closing_hours")),
                "{text}"
            );
        }
    }
}

#[test]
fn different_merchandise_owners_and_conditions_must_not_share_a_schedule() {
    let q = "What time does Uncle Jorge's chocolate stall open?";
    let title = "Puesto de chocolate de tío Jorge";
    let correct = "Tío Jorge vende chocolate en el mercado. El puesto abre de 07:00 a 15:00.";
    assert!(check(TERMS, q, title, correct).is_some());
    for bad in [
        "Tío Jorge vende sushi en el mercado. El puesto abre de 07:00 a 15:00.",
        "Tía Julia vende chocolate en el mercado. El puesto abre de 07:00 a 15:00.",
        "Tío Jorge compra chocolate en el mercado. El puesto abre de 07:00 a 15:00.",
        "Tío Jorge vende chocolate en el mercado. El mercado abre de 07:00 a 15:00.",
        "Tío Jorge vende chocolate y helado en el mercado. El puesto abre de 07:00 a 15:00.",
        "Tío Jorge vende chocolate en el mercado. El puesto no abre de 07:00 a 15:00.",
        "Tío Jorge vende chocolate en el mercado. El puesto abre de 07:00 a 15:00 si no llueve.",
        "Tío Jorge vende chocolate en el mercado. El puesto abre de 07:00 a 15:00. Eso es falso.",
        "Tío Jorge vende chocolate en el mercado. Otro puesto vende chocolate. El puesto abre de 07:00 a 15:00.",
    ] {
        assert!(check(TERMS, q, title, bad).is_none(), "{bad}");
    }
    for wrong in ["Aunt Jorge", "Uncle Jorg", "Uncle Horacio"] {
        assert!(
            check(TERMS, &q.replace("Uncle Jorge", wrong), title, correct).is_none(),
            "{wrong}"
        );
    }
    assert!(check(TERMS, &q.replace("chocolate", "sushi"), title, correct).is_none());
    assert!(check(TERMS, &q.replace("stall", "café"), title, correct).is_none());
}
