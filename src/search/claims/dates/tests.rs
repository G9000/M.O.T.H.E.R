use super::super::{TERMS, check};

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
