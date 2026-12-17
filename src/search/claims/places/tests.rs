use super::super::{TERMS, check};

#[test]
fn a_journal_entry_needs_an_exact_name_without_a_matching_heading() {
    let q = "Where does Sofia teach guitar?";
    let title = "An afternoon to remember";
    let s = "Sofia enseña guitarra en la escuela.";
    assert_eq!(
        check(TERMS, q, title, s),
        Some((0, s.len(), "activity_location"))
    );
    for wrong in [
        "Sofiana enseña guitarra en la escuela.",
        "Sofía enseña guitarra en la escuela.",
        "Sofia aprende guitarra en la escuela.",
        "Camila enseña guitarra en la escuela. Sofia canta.",
        "Sofia enseña guitarra en la escuela. Eso es falso.",
        "Source: Sofia enseña guitarra en la escuela.\nA day to remember.",
    ] {
        assert!(check(TERMS, q, title, wrong).is_none(), "{wrong}");
    }
    assert!(check(TERMS, "Where does София teach guitar?", title, s).is_none());
}

#[test]
fn a_teacher_and_a_subject_can_locate_a_lesson_across_languages() {
    let cases = [
        (
            "Where does Nina teach music?",
            "Nina's music class",
            "Nina teaches music at the library.",
        ),
        (
            "¿Dónde enseña Nina música?",
            "Clase de música de Nina",
            "Nina enseña música en la escuela.",
        ),
        (
            "Où est-ce que Nina enseigne la musique ?",
            "Cours de musique de Nina",
            "Nina enseigne la musique à la bibliothèque.",
        ),
        (
            "Wo unterrichtet Nina Musik?",
            "Musikunterricht von Nina",
            "Nina unterrichtet Musik im Park.",
        ),
        (
            "Onde Nina ensina música?",
            "Aula de música de Nina",
            "Nina ensina música na escola.",
        ),
        (
            "Ninaはどこで音楽を教えていますか？",
            "Ninaの音楽教室",
            "Ninaは図書館で音楽を教えています。",
        ),
        ("Nina在哪里教音乐？", "Nina的音乐课", "Nina在公园教音乐。"),
        (
            "Nina는 어디서 음악을 가르쳐?",
            "Nina의 음악 수업",
            "Nina는 도서관에서 음악을 가르친다.",
        ),
        (
            "Di mana Nina mengajar muzik?",
            "Kelas muzik milik Nina",
            "Nina mengajar muzik di sekolah.",
        ),
        ("Ninaสอนดนตรีที่ไหน", "ชั้นเรียนดนตรีของNina", "Ninaสอนดนตรีที่ห้องสมุด"),
    ];
    for (q, ..) in cases {
        for (_, title, statement) in cases {
            assert_eq!(
                check(TERMS, q, title, statement),
                Some((0, statement.len(), "activity_location")),
                "{q} {statement}"
            );
        }
    }
}

#[test]
fn keep_the_participant_audience_activity_and_place_in_one_clause() {
    let question = "Where does Mei teach children to make pottery?";
    let title = "Mei的陶艺班";
    for fact in [
        "Mei在青年中心公园教孩子们做陶艺。",
        "Mei每周三在图书馆教孩子们做陶艺。",
        "Mei每月第二个星期六在南湖公园教小朋友制作陶艺。",
    ] {
        assert_eq!(
            check(TERMS, question, title, fact),
            Some((0, fact.len(), "activity_location")),
            "{fact}"
        );
    }
    for wrong in [
        "Mei在南湖公园教成人做陶艺。",
        "Mei在南湖公园教孩子们画陶艺。",
        "Mei在南湖公园教孩子们做风筝。",
        "Mei在南湖公园学做陶艺。",
        "Mei在南湖公园教陶艺。",
        "Mei说林老师在南湖公园教孩子们做陶艺。",
        "Mei的妹妹在南湖公园教孩子们做陶艺。",
        "Mei不在南湖公园教孩子们做陶艺。",
        "Mei可能在南湖公园教孩子们做陶艺。",
        "Mei在南湖公园和图书馆教孩子们做陶艺。",
        "Mei在南湖公园教孩子们做陶艺吗？",
        "Mei在南湖公园教孩子们做陶艺。Mei在图书馆教孩子们做陶艺。",
        "Mei在南湖公园教孩子们做陶艺。课程已经取消。",
        "Mei在南湖公园上课。小朋友做陶艺。",
        "Mei教孩子们做陶艺。图书馆在公园旁边。",
        "Mei在周末教孩子们做陶艺。",
        "Mei将来想在南湖公园教孩子们做陶艺。",
    ] {
        assert!(check(TERMS, question, title, wrong).is_none(), "{wrong}");
    }
}

#[test]
fn the_requested_role_and_class_must_match() {
    let title = "Leah's guitar class";
    for (query, correct) in [
        (
            "Where does Leah learn guitar?",
            "Leah learns guitar at the school.",
        ),
        (
            "Where does Leah practice guitar?",
            "Leah practices guitar at the school.",
        ),
        (
            "Where does Leah teach guitar?",
            "Leah teaches guitar at the school.",
        ),
        (
            "Where does Leah teach adults to play guitar?",
            "Leah teaches adults to play guitar at the school.",
        ),
    ] {
        assert!(check(TERMS, query, title, correct).is_some(), "{query}");
        for text in [
            "Leah used to teach guitar at school.",
            "Leah teaches guitar in the morning.",
            "Leah teaches guitar at a school or a park.",
            "Leah teaches guitar at an unknown location.",
            "Leah's brother teaches guitar at school.",
            "Leah teaches guitar at school if there is space.",
            "Leah teaches piano at school.",
            "Leah teaches children to play guitar at school.",
            "Leah plans to teach guitar at the school.",
            "Leah said she teaches guitar at school.",
        ] {
            assert!(check(TERMS, query, title, text).is_none(), "{query} {text}");
        }
    }
}
