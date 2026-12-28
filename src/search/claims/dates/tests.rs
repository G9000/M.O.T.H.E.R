use super::super::{TERMS, check};

#[test]
fn a_person_can_give_the_event_and_its_schedule_in_one_clause() {
    for (q, text, kind) in [
        (
            "When is Felix's exam?",
            "Felix has an exam on Friday.",
            "weekday",
        ),
        (
            "What time is Felix's exam?",
            "Felix tiene un examen a las 09:30.",
            "event_time",
        ),
        (
            "What time is Nina's class?",
            "Nina has a class at 5 pm on Monday.",
            "event_time",
        ),
        (
            "When is Demi's wedding?",
            "Demi se marie le 21 juin.",
            "event_date",
        ),
        (
            "When does Rita's concert start?",
            "Rita's concert begins at 18:00.",
            "event_time",
        ),
    ] {
        assert_eq!(
            check(TERMS, q, "Journal", text),
            Some((0, text.len(), kind)),
            "{q}"
        );
    }
    for text in [
        "Felix has an exam and a meeting on Friday.",
        "Felix has an examination room on Tuesday.",
        "Felix has an exam at 14:75 on Monday.",
        "Felix has an exam on 29 February 2027.",
        "Felix has an exam on Tuesday. It was cancelled.",
        "Felix has an exam on Tuesday. Felix has an exam on Friday.",
        "Felix's sister has an exam on Tuesday.",
    ] {
        assert!(
            check(TERMS, "When is Felix's exam?", "Journal", text).is_none(),
            "{text}"
        );
    }
}

#[test]
fn a_replacement_date_requires_the_same_participant_and_event() {
    let title = "Rita's dental appointment";
    let change =
        "Correction: Rita Park's dentist appointment was moved to 27 April at the Linden clinic.";
    let prefix = "Source: 📅\n  ";
    let body = format!("{prefix}{change} The 19 April slot was canceled.");
    for q in [
        "Rita的牙科预约改到哪天了？",
        "Rita的牙醫預約改期到幾號？",
        "What day was Rita's dental appointment moved to?",
        "When is Rita's dentist appointment?",
    ] {
        assert_eq!(
            check(TERMS, q, title, &body),
            Some((prefix.len(), prefix.len() + change.len(), "event_date")),
            "{q}"
        );
    }
    let q = "What date was Rita's concert rescheduled for?";
    let fact = "更正：Rita的音乐会改到8月12日。";
    assert_eq!(
        check(TERMS, q, "Rita的音乐会", fact),
        Some((0, fact.len(), "event_date"))
    );
    let q = "林小雨的音乐会改到哪一天了？";
    let fact = "Lin Xiaoyu's concert was rescheduled for 28 August.";
    assert_eq!(
        check(TERMS, q, "Lin Xiaoyu's concert", fact),
        Some((0, fact.len(), "event_date"))
    );

    let q = "Rita的牙科预约改到哪天了？";
    for bad in [
        "Rita's dental appointment is on 27 April.",
        "Rita's dental appointment was cancelled.",
        "Rita's dental appointment moved to 31 April.",
        "Rita's dental appointment might be moved to 27 April.",
        "Rita's dental appointment moved to 27 April or 28 April.",
        "Rita's dental appointment moved to 27 April if possible.",
        "Rita's doctor's appointment moved to 27 April.",
        "Rita's mother’s dentist appointment moved to 27 April.",
        "Rita and Finn's dentist appointment moved to 27 April.",
        "Rita Park’s friend's dentist appointment moved to 27 April.",
        "Rita Park's dentist appointment moved to 27 April at the hospital if free.",
        "Rina Park's dentist appointment moved to 27 April.",
        "Rita Park's dentist appointment moved to 27 April. The April 27 slot was cancelled.",
        "Rita Park's dentist appointment moved to 27 April. The slot was cancelled.",
        "Rita Park's dentist appointment moved to 27 April. The 31 April slot was cancelled.",
        "Rita Park's dentist appointment moved to 27 April. The 10 April slot was canceled. This is unconfirmed.",
        "Rita Park's dentist appointment moved to 27 April. It has since been moved again.",
    ] {
        assert!(check(TERMS, q, title, bad).is_none(), "{bad}");
    }
    assert!(check(TERMS, q, "An ordinary journal", change).is_none());
}

#[test]
fn clocks_and_dates_are_distinct_for_all_question_languages() {
    let questions = [
        "What time is Rita's concert?",
        "¿A qué hora es el concierto de Rita?",
        "À quelle heure a lieu le concert de Rita ?",
        "Um wie viel Uhr ist das Konzert von Rita?",
        "A que horas é o concerto de Rita?",
        "Ritaのコンサートは何時ですか？",
        "Rita的音乐会是几点？",
        "Rita의 콘서트는 몇 시야?",
        "Pukul berapa konsert milik Rita?",
        "คอนเสิร์ตของRitaกี่โมง",
    ];
    for q in questions {
        for fact in [
            "Rita's concert starts at seven pm.",
            "El concierto de Rita es a las siete de la tarde.",
            "Le concert de Rita a lieu à sept heures.",
            "Das Konzert von Rita ist um neun Uhr.",
            "O concerto de Rita é às 19:00.",
            "Ritaのコンサートは午後七時です。",
            "Rita的音乐会在下午七点开始。",
            "Rita의 콘서트는 오후 일곱 시입니다.",
            "Konsert milik Rita pada pukul tujuh malam.",
            "คอนเสิร์ตของRitaเริ่มเวลาเจ็ดโมงเช้า",
        ] {
            let prefix = "🎵 Musik. ";
            let text = format!("{prefix}{fact}");
            assert_eq!(
                check(TERMS, q, "Memories", &text),
                Some((prefix.len(), text.len(), "event_time")),
                "{q} {text}"
            );
            assert!(check(TERMS, "What date is Rita's concert?", "Memories", &text).is_none());
        }
        for text in [
            "Rita's concert is on 13 February.",
            "Rita's concert is on Monday.",
            "Rita's concert is at 14pm.",
            "Rita's concert is at 10:77.",
            "Rita's concert is at 7pm. It has been cancelled.",
            "Rita's concert is at midnight. It was moved to noon.",
            "Rita's concert is at five pm or six pm.",
            "Rita's concert is at the school.",
            "Rita's workshop is at 19:00.",
            "Rita's friend has a concert at 7pm.",
            "Rita has a concert. The concert is at 8pm.",
            "Rita's concert is at 8pm. Rita's concert is at 9pm.",
            "Rita's concert was wonderful.\n## Details\nRita's concert is at 17:00.",
        ] {
            assert!(check(TERMS, q, "Memories", text).is_none(), "{q} {text}");
        }
    }
}

#[test]
fn a_single_event_can_give_both_its_date_and_its_start_time() {
    let questions = [
        ("When is Rita's concert?", "event_date"),
        ("¿En qué fecha es el concierto de Rita?", "event_date"),
        ("What time is Rita's concert?", "event_time"),
    ];
    let prefix = "🎻 Concert notes. ";
    for statement in [
        "Rita's concert is on 8 May at 19:30.",
        "Rita's concert starts on May 8, 2027 at seven pm.",
        "El concierto de Rita es el 8 de mayo a las 19:30.",
        "Le concert de Rita a lieu le 8 mai à 19:30.",
        "Das Konzert von Rita findet am 8. Mai um 19:30 Uhr statt.",
        "O concerto de Rita será no dia 8 de maio às 19:30.",
        "Konsert milik Rita pada 8 Mei pukul 19:30.",
        "Ritaのコンサートは5月8日午後七時に始まります。",
        "Rita的音乐会在5月8日下午七点开始。",
        "Rita의 콘서트는 5월 8일 오후 일곱 시입니다.",
        "คอนเสิร์ตของRitaจัดวันที่ 8 พฤษภาคม เวลา 19:30.",
    ] {
        let body = format!("{prefix}{statement}");
        for (question, kind) in questions {
            assert_eq!(
                check(TERMS, question, "Log", &body),
                Some((prefix.len(), body.len(), kind)),
                "{question} {statement}"
            );
        }
    }
    for bad in [
        "Rita's concert is on 31 April at 19:30.",
        "Rita's concert is on 3/4/2028 at 19:30.",
        "Rita's concert is on 8 May at 19:65.",
        "Rita's concert is on 8 May at 19:30 pm.",
        "Rita's concert is on 8 May at 19:30 or 20:30.",
        "Rita's concert is on 8 May at 19:30. It was cancelled.",
        "Rita's concert is on 8 May at 19:30. Rita's concert is on 9 May at 18:00.",
        "Rita's concert is on 8 May at 19:30 if the room is free.",
        "Rita's rehearsal is on 8 May at 19:30.",
        "Mila's concert is on 8 May at 19:30.",
        "Rita的音乐会在5月8日下午七点或八点开始。",
    ] {
        for (question, _) in questions {
            assert!(
                check(TERMS, question, "Log", bad).is_none(),
                "{question} {bad}"
            );
        }
    }
}

#[test]
fn dates_belong_to_a_specific_event_in_each_language() {
    let pairs = [
        (
            "When is Rita's concert?",
            "Rita's concert",
            "Rita's concert is on April 23, 2027.",
        ),
        (
            "¿Cuándo es el concierto de Rita?",
            "Concierto de Rita",
            "El concierto de Rita será el 23 de abril de 2027.",
        ),
        (
            "Quand a lieu le concert de Rita ?",
            "Concert de Rita",
            "Le concert de Rita a lieu le 23 avril.",
        ),
        (
            "Wann ist das Konzert von Rita?",
            "Konzert von Rita",
            "Das Konzert von Rita findet am 23. April 2027 statt.",
        ),
        (
            "Quando é o concerto de Rita?",
            "Concerto de Rita",
            "O concerto de Rita será em 23 de abril.",
        ),
        (
            "Ritaのコンサートはいつですか？",
            "Ritaのコンサート",
            "Ritaのコンサートは2027年4月23日です。",
        ),
        (
            "Rita的音乐会是什么时候？",
            "Rita的音乐会",
            "Rita的音乐会在4月23日。",
        ),
        (
            "Rita의 콘서트는 언제야?",
            "Rita의 콘서트",
            "Rita의 콘서트는 2027년 4월 23일입니다.",
        ),
        (
            "Bila konsert milik Rita?",
            "Konsert milik Rita",
            "Konsert milik Rita pada 23 April 2027.",
        ),
        (
            "คอนเสิร์ตของRitaเมื่อไหร่",
            "คอนเสิร์ตของRita",
            "คอนเสิร์ตของRitaจัดวันที่ 23 เมษายน.",
        ),
    ];
    let dates = [
        "What date is Rita's concert?",
        "¿En qué fecha es el concierto de Rita?",
        "À quelle date aura lieu le concert de Rita ?",
        "An welchem Datum ist das Konzert von Rita?",
        "Em que data é o concerto de Rita?",
        "Ritaのコンサートは何月何日ですか？",
        "Rita的音乐会是几号？",
        "Rita의 콘서트는 몇 월 며칠이에요?",
        "Apakah tarikh konsert milik Rita?",
        "คอนเสิร์ตของRitaวันที่เท่าไหร่",
    ];
    for q in dates.into_iter().chain(pairs.map(|(q, ..)| q)) {
        for (_, title, statement) in pairs {
            assert_eq!(
                check(TERMS, q, title, statement),
                Some((0, statement.len(), "event_date")),
                "{q} {statement}"
            );
        }
    }
    for q in dates {
        for text in ["Rita's concert is on Sunday.", "Rita's concert is at 3pm."] {
            assert!(check(TERMS, q, "Rita's concert", text).is_none(), "{q}");
        }
    }
}

#[test]
fn the_immediately_preceding_sentence_must_establish_the_same_participant_and_event() {
    let q = "Quand a lieu le concert de Rosa ?";
    let title = "Rosa's concert";
    let body = "Rosa has a concert. The concert is on 8 May.";
    assert_eq!(
        check(TERMS, q, title, body),
        Some((0, body.len(), "event_date"))
    );
    for text in [
        "The concert is on 8 May.",
        "Rosa heard about a concert. The concert is on 8 May.",
        "Rosa has a rehearsal. The concert is on 8 May.",
        "Rosa has a concert. The rehearsal is on 8 May.",
        "Rosa has a concert. Rosa saw Nina. The concert is on 8 May.",
        "Rosa has a concert.\n\nThe concert is on 8 May.",
        "Rosa has a concert. Nina's concert is on 8 May.",
        "If Rosa has a concert. The concert is on 8 May.",
        "Rosa has a concert. The concert is on 8 May. It was rescheduled.",
        "Rosa's concert is on 8 May. The concert is on 9 May.",
        "Rosa's concert is on May 8 or May 9.",
        "Rosa's concert is on May 8 and might be postponed.",
        "Rosa's concert is on May 8? I can't confirm it.",
        "Rosa's concert is on 8 May if the hall is free.",
        "Rosa's concert is on 7 May and 9 May.",
        "Rosa's concert is on 7 May and on Wednesday.",
        "Rosa's concert is on 7 May and in June.",
        "Rosa's concert is on 31 April.",
        "Rosa's concert is on February 29, 2025.",
        "Rosa's concert is on 2026-02-29.",
        "Rosa's concert is on 8/5/2027.",
        "Rosa's concert is on 8 May. Correction: that date was wrong.",
        "Rosa's concert is on May Street 12.",
        "Rosa's concert is on 5 tickets.",
    ] {
        assert!(check(TERMS, q, title, text).is_none(), "{text}");
    }
}

#[test]
fn a_place_and_time_must_describe_one_event() {
    let title = "Rita's meeting";
    for (q, fact) in [
        (
            "Where is Rita's meeting held?",
            "Rita's meeting is held at Lake House on 21 May.",
        ),
        (
            "When is Rita's meeting?",
            "Rita's meeting is on 21 May at Lake House.",
        ),
        (
            "When is Rita's meeting?",
            "Rita's meeting is held at Lake House on 21 May.",
        ),
        (
            "What time is Rita's meeting?",
            "Rita's meeting starts at 19:30 at Lake House.",
        ),
        (
            "What time is Rita's meeting?",
            "Rita's meeting is on Thursday at 19:30.",
        ),
    ] {
        assert!(check(TERMS, q, title, fact).is_some(), "{q} / {fact}");
    }
    for fact in [
        "Rita's meeting is on 31 April at Lake House.",
        "Rita's meeting is on 21 May at 32:00.",
        "Rita's meeting is on 21 May at Lake House or the school.",
        "Rita's meeting is on 21 May at Lake House. It was cancelled.",
    ] {
        assert!(
            check(TERMS, "When is Rita's meeting?", title, fact).is_none(),
            "{fact}"
        );
    }
}

#[test]
fn first_person_and_verb_phrases_preserve_the_original_scope() {
    for (q, title, text) in [
        (
            "When is my exam?",
            "Mi examen",
            "Mi examen es el 2028-02-29.",
        ),
        (
            "私の会議はいつですか？",
            "My meeting",
            "My meeting is on 29 February.",
        ),
        (
            "Wann ist der Umzug von Vera?",
            "Vera's move",
            "Vera is moving to Bristol. The move is on 16 June.",
        ),
        (
            "When is Pablo's move?",
            "Mudanza de Pablo",
            "Pablo se muda a León. La mudanza será el 14 de julio y viene su familia.",
        ),
        (
            "When is Jin's trip?",
            "Jin's trip",
            "Jin has a trip. The trip is on January 11.",
        ),
        (
            "What date is Rosa's concert?",
            "Concerto de Rosa",
            "O concerto de Rosa será no dia 7 de maio.",
        ),
    ] {
        assert_eq!(
            check(TERMS, q, title, text),
            Some((0, text.len(), "event_date")),
            "{q} {text}"
        );
    }
    for text in [
        "Vera is moving a piano. The move is on 16 June.",
        "Vera's sister is moving to Bristol. The move is on 16 June.",
        "Vera is moving to Bristol. The move was cancelled.",
        "Vera is moving to Bristol. The move is on 16 June if her offer is accepted.",
        "Vera is moving to Bristol. The move is on 16 June and was cancelled.",
        "Vera is moving to Bristol. The move is on 16 June and will be on 17 June.",
        "Vera is moving to Bristol. That was a mistake. The move is on 16 June.",
    ] {
        assert!(
            check(TERMS, "When is Vera's move?", "Vera's move", text).is_none(),
            "{text}"
        );
    }
}
