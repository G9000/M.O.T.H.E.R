//! A question can match a whole record even if the value came from an
//! unrelated sentence. Check the narrative before a weak hit is accepted.
//! This stage can withhold support, never turn an unverified lead into proof.
use super::words;
use crate::search::{claims, dialogue, question};

#[derive(Clone, Copy)]
pub(super) enum Detail {
    Duration,
    Colour,
    Ownership,
    Sale,
    Winner,
    Gift,
}

fn starts(text: &str, forms: &str) -> bool {
    forms.split('|').any(|s| text.starts_with(s))
}

fn contains(text: &str, forms: &str) -> bool {
    forms.split('|').any(|s| text.contains(s))
}

fn has_word(text: &str, terms: &str) -> bool {
    words(text).any(|w| terms.split_whitespace().any(|term| w == term))
}

/// Numbers used for times, dates, addresses and quantities are common
/// in receipts. Require a monetary unit or an explicit cost expression.
pub(super) fn monetary(text: &str) -> bool {
    text.contains(['$', '€', '£', '¥', '￥', '₹', '₩', '₽', '฿'])
        || contains(text, "元|块钱|塊錢|円|価格|费用|費用|花了|免费|免費|無料|원|공짜|무료|บาท|ไม่เสียเงิน")
        || words(text).any(|w| w.strip_prefix("rm").is_some_and(|s| s.starts_with(char::is_numeric)))
        || has_word(text, "euro euros dollar dollars pound pounds sterling pesos reais real ringgit francs cents cent usd eur gbp myr cad aud jpy
            pay paid pays paying spend spent cost costs fee fare price priced charge charges charged raised donated free complimentary nothing
            pago pagó pagou pagaron pagar pagué payé payée payés coûté coûte prix cuesta costó costo preço precio custa custou gastó gastou
            pagato bezahlt bezahlte zahlte kostet kostete preis gebühr bayar dibayar harga kos percuma gratis gratuit gratuite kostenlos grátis")
}

impl Detail {
    pub(super) fn request(q: &str) -> Option<Self> {
        if starts(
            q,
            "combien de temps |cuánto tiempo |cuánto dur|quanto tempo |quanto dur|wie lange |wie lang dauer|quanto è durat|berapa lama ",
        ) || q.starts_with("how long ")
            && has_word(
                q,
                "last lasts lasted take takes took spend spent wait waited",
            )
            || contains(q, "何分間|何時間|多少分钟|多久|多长时间|몇 분|몇 시간")
            || q.contains("何分") && !contains(q, "何時|何分に")
        {
            Some(Self::Duration)
        } else if starts(
            q,
            "what colour |what color |which colour |which color |de qué color |quelle couleur |de quelle couleur |welche farbe |de que cor |qual a cor |apa warna |che colore ",
        ) || contains(q, "什么颜色|什麼顏色|何色|무슨 색|어떤 색")
        {
            Some(Self::Colour)
        } else if starts(
            q,
            "who owns |who owned |who is the owner of |a quién pertenece |quién es el dueño |à qui appartient |wem gehört |a quem pertence |siapa pemilik ",
        ) {
            Some(Self::Ownership)
        } else if starts(
            q,
            "who sold |who sells |quién vendió |quién vende |qui a vendu |qui vend |wer verkaufte |wer verkauft |quem vendeu |quem vende |siapa yang menjual ",
        ) {
            Some(Self::Sale)
        } else if starts(
            q,
            "who won |quién ganó |qui a gagné |wer gewann |wer hat gewonnen |quem venceu |quem ganhou |chi ha vinto |siapa yang menang ",
        ) {
            Some(Self::Winner)
        } else if q.starts_with("what did ")
            && q.contains(" give ")
            && !contains(q, " give up| give in| give away")
        {
            Some(Self::Gift)
        } else {
            None
        }
    }

    pub(super) fn open_vocabulary(self) -> bool {
        !matches!(self, Self::Duration | Self::Gift)
    }

    pub(super) fn present(self, text: &str) -> bool {
        match self {
            Self::Colour => claims::has_colour(text) || has_word(text, "multicoloured multicolored transparent colourless colorless incolore farblos"),
            Self::Duration => has_word(text, "second seconds minute minutes hour hours hr hrs min day days week weeks month months year years overnight all-day
                segundo segundos minuto minutos hora horas día días semana semanas mes meses año años medio media
                seconde secondes heure heures journée jours jour semaines mois ans demi demie
                sekunden minuten stunde stunden tag tage tagen wochen monate jahre
                giorni minuti ore anni dias anos saat minit jam hari minggu bulan tahun")
                || contains(text, "時間|分間|分ほど|分钟|分鐘|小时|小時|天|星期|시간|분간|นาที|ชั่วโมง")
                || text.contains(char::is_numeric) && text.contains(['分','秒','분','초']),
            Self::Ownership => has_word(text, "owns owned owner belongs proprietors proprietor dueño dueña propietario propietaria pertenece appartient propriétaire gehört besitzer eigentümer dono dona pertence pemilik milik punya possiede proprietario")
                || contains(text, "'s |’s |の持ち主|所有者|属于|屬於|주인|소유"),
            Self::Sale => has_word(text, "sold sells selling seller vendor bought purchased vende vendió vendedor vendedora compró vend vendu vendue acheté vendeur vendeuse verkauft verkaufte gekauft verkäufer vendeu comprou menjual jual beli penjual")
                || contains(text, "売っ|売る|售出|销售|卖给|賣給|팔았|판매"),
            Self::Gift => has_word(text,"give gives gave given presented offered handed donated bought provided sent dio regaló entregó donné offert remis gab geschenkt deu ofereceu") || contains(text,"送给|渡した|건넸"),
            Self::Winner => has_word(text, "won winner winners winning awarded victory first ganó ganador ganadora primer gagné gagnant gagnante remporté première premier sieger siegerin gewann gewonnen ganhou venceu vencedor campeã vinto vincitore menang pemenang")
                || contains(text, "優勝|获胜|獲勝|赢得|贏得|우승"),
        }
    }
}

/// A second person's statement cannot supply the missing value. A pronoun
/// can still refer back to the subject of the immediately preceding sentence.
pub(super) fn supports(
    anchor: Option<&str>,
    story: &str,
    terms: &[String],
    plausible: impl Fn(&str) -> bool,
) -> bool {
    let shared: Vec<_> = terms
        .iter()
        .filter(|t| t.chars().count() >= 4 && question::whole_phrase(story, t))
        .collect();
    let mut previous = false;
    let mut supported = false;
    // Case folding removes the capital that normally signals the start
    // of a sentence. Keep the boundaries explicit even in lowercase notes.
    for sentence in story.split_inclusive(['.', '!', '?', '。', '！', '？', '\n', ';', '；']) {
        let sentence = sentence.trim();
        if claims::withdrawal(sentence) {
            return false;
        }
        let relevant = anchor.as_ref().map_or_else(
            || shared.len() < 2 || shared.iter().any(|t| question::whole_phrase(sentence, t)),
            |name| question::whole_phrase(sentence, name),
        );
        let continuation = previous
            && (starts(
                sentence,
                "he |she |it |they |his |her |the |this |il |elle |le |la |el |ella |él |er |sie |es |der |die |das |ele |ela |dia |他|她|它|その|これ|그 ",
            ) || sentence.starts_with(char::is_numeric));
        previous = relevant;
        if (relevant || continuation)
            && !sentence.ends_with(dialogue::QUESTION_MARKS)
            && !uncertain(sentence)
            && plausible(sentence)
        {
            supported = true;
        }
    }
    supported
}

fn uncertain(sentence: &str) -> bool {
    // "No charge" is a zero price. Keep other negations in the same
    // statement, including those before or after the price phrase.
    if sentence.contains("no ") {
        for phrase in ["no charge", "no cost", "no fee"] {
            if question::whole_phrase(sentence, phrase) {
                return claims::qualified(&sentence.replace(phrase, "free"));
            }
        }
    }
    claims::qualified(sentence)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_later_retraction_cancels_support_and_zero_is_a_valid_price() {
        let verify = |s| supports(None, s, &[], monetary);
        assert!(verify("there is no charge for entry."));
        assert!(!verify("there might be no charge for entry."));
        assert!(!verify("entry costs ten euros. that was incorrect."));
    }

    #[test]
    fn an_answer_needs_a_statement_about_the_right_person() {
        let test = |s| supports(Some("hazel"), s, &[], |s| Detail::Colour.present(s));
        assert!(!test("hazel was there. clara chose blue."));
        assert!(!test("did hazel choose green?"));
        assert!(test("hazel chose green."));
        assert!(test("hazel checked the samples. she chose green."));
        assert!(!test("hazel might choose blue."));
        assert!(!test("hazel won't choose blue."));
        assert!(!test("hazel won’t choose blue."));
    }

    #[test]
    fn the_value_cannot_come_from_another_topic() {
        let terms = ["marathon".to_owned(), "team".to_owned()];
        assert!(!supports(
            None,
            "the team marathon was on saturday. sam won the raffle.",
            &terms,
            |s| Detail::Winner.present(s)
        ));
        assert!(supports(
            None,
            "the team marathon was on saturday. alex won the marathon.",
            &terms,
            |s| Detail::Winner.present(s)
        ));
    }
}
