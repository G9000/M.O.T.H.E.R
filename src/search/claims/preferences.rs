//! Match a personal preference in a single statement. One purchase cannot
//! establish a habit, and liking something does not make it a favourite.
use super::{
    Claim, SENTENCE_END, Subject,
    account::{self, Statement},
    phrasing::{prefix, suffix, without_article},
    qualified,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Choice {
    Favourite,
    Likes,
    Avoids,
    Order,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Category {
    Food,
    Drink,
    Coffee,
    Tea,
    Colour,
}

impl Category {
    fn includes(self, value: Self) -> bool {
        self == value || self == Self::Drink && matches!(value, Self::Coffee | Self::Tea)
    }
}

fn category(s: &str) -> Option<Category> {
    Some(match s.trim() {
        "food" | "dish" | "meal" | "comida" | "plato" | "plat" | "食物" | "菜" | "食べ物" => {
            Category::Food
        }
        "drink" | "beverage" | "bebida" | "boisson" | "饮料" | "飲料" | "飲み物" => {
            Category::Drink
        }
        "coffee" | "café" | "咖啡" | "コーヒー" => Category::Coffee,
        "tea" | "té" | "thé" | "茶" | "お茶" => Category::Tea,
        "colour" | "color" | "couleur" | "颜色" | "顏色" | "色" => Category::Colour,
        _ => return None,
    })
}

fn value(s: &str) -> Option<Category> {
    let s = without_article(prefix(s, "a |an |the ").unwrap_or(s));
    Some(match s {
        "tea" | "té" | "thé" | "chai" | "matcha" | "oolong" | "earl grey" | "té verde"
        | "thé vert" | "茶" | "绿茶" | "綠茶" | "紅茶" | "红茶" | "緑茶" => {
            Category::Tea
        }
        "coffee" | "café" | "espresso" | "latte" | "cappuccino" | "americano" | "mocha"
        | "café con leche" | "咖啡" | "拿铁" | "拿鐵" | "コーヒー" => Category::Coffee,
        "water" | "milk" | "juice" | "lemonade" | "agua" | "leche" | "agua mineral" | "eau"
        | "lait" | "水" | "牛奶" | "果汁" => Category::Drink,
        "pizza" | "pasta" | "rice" | "ramen" | "sushi" | "bread" | "fish" | "meat" | "peanuts"
        | "nuts" | "seafood" | "noodles" | "arroz" | "pescado" | "carne" | "riz" | "poisson"
        | "viande" | "米饭" | "米飯" | "寿司" | "拉面" | "花生" => Category::Food,
        "red" | "blue" | "orange" | "yellow" | "green" | "pink" | "purple" | "black" | "white"
        | "rojo" | "azul" | "verde" | "bleu" | "rouge" | "vert" | "红色" | "蓝色" | "绿色" => {
            Category::Colour
        }
        _ => {
            let (modifier, item) = s.split_once(' ')?;
            match (modifier, item) {
                ("green" | "black" | "white" | "iced" | "jasmine" | "mint" | "herbal", "tea") => {
                    Category::Tea
                }
                ("black" | "iced" | "white" | "decaf", "coffee")
                | ("iced" | "oat" | "vanilla", "latte") => Category::Coffee,
                ("orange" | "apple" | "mango", "juice") => Category::Drink,
                _ => return None,
            }
        }
    })
}

pub(super) struct Request<'a> {
    person: &'a str,
    choice: Choice,
    kind: Option<Category>,
}

fn ask(q: &str) -> Option<(&str, Choice, Option<Category>)> {
    if let Some(rest) = prefix(q, "what is |which is ") {
        let (name, topic) = rest
            .split_once("'s ")
            .or_else(|| rest.strip_prefix("my ").map(|s| ("i", s)))?;
        if let Some(item) = prefix(topic, "favourite |favorite |preferred ") {
            return Some((name, Choice::Favourite, Some(category(item)?)));
        }
        let item = prefix(topic, "usual |regular |go-to ")?;
        return Some((
            name,
            Choice::Order,
            if item == "order" {
                None
            } else {
                Some(category(item.strip_suffix(" order").unwrap_or(item))?)
            },
        ));
    }
    if let Some(tail) = prefix(q, "cuál es |quel est |quelle est ") {
        let (item, name) = without_article(tail).split_once(" de ")?;
        let item = suffix(item, " favorito| favorita| préféré| préférée")?;
        return Some((name, Choice::Favourite, Some(category(item)?)));
    }
    if let Some((name, item)) = q
        .split_once("最喜欢的")
        .or_else(|| q.split_once("最喜歡的"))
    {
        return Some((
            name,
            Choice::Favourite,
            Some(category(suffix(item, "是什么|是什麼")?)?),
        ));
    }
    if let Some((name, item)) = q.split_once("の好きな") {
        return Some((
            name,
            Choice::Likes,
            Some(category(suffix(item, "は何ですか|は何")?)?),
        ));
    }
    for (ending, choice, kind) in [
        ("喜欢吃什么|喜歡吃什麼", Choice::Likes, Category::Food),
        ("喜欢喝什么|喜歡喝什麼", Choice::Likes, Category::Drink),
        ("不吃什么|不吃什麼", Choice::Avoids, Category::Food),
    ] {
        if let Some(name) = suffix(q, ending) {
            return Some((name, choice, Some(kind)));
        }
    }
    let (kind, rest) = if let Some(rest) = prefix(q, "what does |what do ") {
        (None, rest)
    } else {
        let (item, rest) = prefix(q, "what |which ")?.split_once(" does ")?;
        (Some(category(item)?), rest)
    };
    if kind.is_none() {
        if let Some(name) = suffix(rest, " like to eat| enjoy eating") {
            return Some((name, Choice::Likes, Some(Category::Food)));
        }
        if let Some(name) = suffix(rest, " like to drink| enjoy drinking") {
            return Some((name, Choice::Likes, Some(Category::Drink)));
        }
        if let Some(name) = rest.strip_suffix(" avoid eating") {
            return Some((name, Choice::Avoids, Some(Category::Food)));
        }
        if let Some(name) = rest.strip_suffix(" avoid drinking") {
            return Some((name, Choice::Avoids, Some(Category::Drink)));
        }
    }
    for (end, choice) in [
        (" like best| prefer", Choice::Favourite),
        (" like| enjoy", Choice::Likes),
        (" avoid", Choice::Avoids),
        (
            " usually order| always order| normally order",
            Choice::Order,
        ),
    ] {
        if let Some(name) = suffix(rest, end) {
            return Some((name, choice, kind));
        }
    }
    None
}

pub(super) fn request(q: &str) -> Option<Request<'_>> {
    let (person, choice, kind) = ask(q
        .trim_start_matches('¿')
        .trim_end_matches(['?', '？'])
        .trim())?;
    let person = match person.trim() {
        "i" | "我" | "私" => "i",
        name if account::explicit_actor(name)
            && !name.split_whitespace().any(|w| {
                matches!(
                    w,
                    "and"
                        | "or"
                        | "y"
                        | "et"
                        | "not"
                        | "never"
                        | "usually"
                        | "also"
                        | "really"
                        | "still"
                        | "no"
                        | "longer"
                        | "always"
                        | "normally"
                )
            }) =>
        {
            Subject::new(name)?.literal()
        }
        _ => return None,
    };
    Some(Request {
        person,
        choice,
        kind,
    })
}

impl Request<'_> {
    /// Require explicit evidence of a habit. For ordinary likes the
    /// vocabulary is open, so only veto claims we can actually classify.
    pub(super) fn requires_check(&self) -> bool {
        self.choice == Choice::Order
    }

    pub(super) fn first_person(&self) -> bool {
        self.person == "i"
    }

    fn detail<'a>(&self, text: &'a str) -> Option<&'a str> {
        let rest = if self.first_person() {
            prefix(text, "i |my |我|私")?
        } else {
            text.strip_prefix(self.person)?
        };
        if !self.first_person() && !rest.starts_with([' ', '\'', '’', '喜', '最', '不', '通', 'は'])
        {
            return None;
        }
        Some(rest.trim_start())
    }

    fn predicate(&self, rest: &str) -> Option<(Choice, Category)> {
        let property = prefix(rest, "'s |’s ").or_else(|| self.first_person().then_some(rest));
        if let Some((item, answer)) = property
            .and_then(|s| prefix(s, "favorite |favourite |preferred "))
            .and_then(|s| s.split_once(" is "))
            .or_else(|| prefix(rest, "最喜欢的|最喜歡的")?.split_once('是'))
        {
            let answer = value(answer)?;
            return category(item)?
                .includes(answer)
                .then_some((Choice::Favourite, answer));
        }
        if let Some(order) = property.and_then(|s| prefix(s, "usual |regular |go-to ")) {
            let (item, answer) = order.split_once(" is ")?;
            let answer = value(answer)?;
            if item == "order"
                || category(item.strip_suffix(" order").unwrap_or(item))?.includes(answer)
            {
                return Some((Choice::Order, answer));
            }
        }
        if let Some(answer) = rest
            .strip_prefix('は')
            .and_then(|s| s.strip_suffix("が好きです"))
        {
            return Some((Choice::Likes, value(answer)?));
        }
        for (verbs, choice) in [
            (
                "prefers |prefer |préfère |prefiere |最喜欢|最喜歡",
                Choice::Favourite,
            ),
            (
                "likes |like |loves |love |enjoys |enjoy |aime |喜欢|喜歡",
                Choice::Likes,
            ),
            ("avoids |avoid |evita |évite |不吃|不喝", Choice::Avoids),
            (
                "usually orders |always orders |normally orders |usually order |always order |suele pedir |通常点|通常點",
                Choice::Order,
            ),
        ] {
            if let Some(answer) = prefix(rest, verbs) {
                if let Some(item) = prefix(answer, "to eat |eating |吃") {
                    return (value(item)? == Category::Food).then_some((choice, Category::Food));
                }
                if let Some(item) = prefix(answer, "to drink |drinking |喝") {
                    let drink = value(item)?;
                    return Category::Drink.includes(drink).then_some((choice, drink));
                }
                return Some((choice, value(answer)?));
            }
        }
        None
    }

    pub(super) fn screen(&self, body: &str) -> Option<Claim> {
        if let Some(claim) = self.locate(body) {
            return Some(claim);
        }
        super::narrative(body)
            .1
            .split_inclusive(SENTENCE_END)
            .any(|s| {
                let text =
                    super::canonical(s.trim().trim_end_matches(['.', '。', '!', '！', '?', '？']));
                self.detail(&text)
                    .is_some_and(|rest| self.predicate(rest).is_some() || denied(rest))
            })
            .then_some(Claim::Review("uncertain_account"))
    }

    fn locate(&self, body: &str) -> Option<Claim> {
        let classify = |text: &str| {
            let detail = self.detail(text);
            let possible_reference = detail.or_else(|| prefix(text, "he |she |they "));
            if possible_reference.is_some_and(denied) {
                return Statement::Disputed;
            }
            let Some((choice, kind)) = detail.and_then(|s| self.predicate(s)) else {
                return Statement::Other;
            };
            if self.kind.is_some_and(|asked| !asked.includes(kind)) {
                return Statement::Other;
            }
            if choice == self.choice || self.choice == Choice::Likes && choice == Choice::Favourite
            {
                if qualified(text) {
                    return Statement::Disputed;
                }
                return Statement::Direct(match choice {
                    Choice::Order => "usual_order",
                    Choice::Avoids => "avoidance",
                    _ => "preference",
                });
            }
            if choice == Choice::Avoids || self.choice == Choice::Avoids {
                Statement::Disputed
            } else {
                Statement::Other
            }
        };
        let claim = account::inspect(body, |s| s.split_inclusive(SENTENCE_END), classify);
        matches!(claim, Claim::Direct { .. }).then_some(claim)
    }
}

fn denied(rest: &str) -> bool {
    prefix(rest, "dislikes |dislike |hates |hate |no longer |never |doesn't |doesn’t |don't |don’t |does not |do not |不喜欢|不喜歡").is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::claims::normalize_question;

    #[test]
    fn translated_preferences_keep_the_exact_original_sentence() {
        let intro = "🍽 Dimanche.\n";
        for (q, answer) in [
            ("What is Mila's favourite drink?", "Mila préfère le café."),
            (
                "¿Cuál es la comida favorita de Nur?",
                "Nur's favorite food is sushi.",
            ),
            ("What tea does Jun like?", "Jun喜欢喝绿茶。"),
            ("Ana喜欢吃什么？", "Ana loves pasta."),
            ("What drink does Remy like?", "Remyはコーヒーが好きです。"),
            ("Which food does Hana avoid?", "Hana evita la carne."),
            (
                "What is Sam's usual coffee order?",
                "Sam usually orders an iced latte.",
            ),
            ("What do I avoid eating?", "我不吃花生。"),
        ] {
            let normalized = normalize_question(q);
            let r = request(&normalized).unwrap();
            assert_eq!(r.first_person(), q.contains(" I "));
            let text = format!("{intro}{answer}");
            assert!(
                matches!(r.screen(&text), Some(Claim::Direct { start, end, .. })
                if &text[start..end] == answer),
                "{q}"
            );
        }
    }

    #[test]
    fn another_person_category_polarity_or_habit_cannot_fill_the_gap() {
        let r = request("what is sal's favorite drink?").unwrap();
        for body in [
            "Sally prefers tea.",
            "Sal's sister prefers coffee.",
            "Sal likes tea.",
            "Sal prefers pizza.",
            "Sal usually orders coffee.",
            "Sal prefers coffee?",
            "Sal prefers tea. Sal avoids tea.",
            "Sal prefers tea. Sal prefers coffee.",
            "Sal prefers tea. That was wrong.",
            "Sal prefers tea or coffee.",
            "## Details\nSal prefers tea.",
        ] {
            assert!(r.locate(body).is_none(), "{body}");
        }
        let order = request("what does sal usually order?").unwrap();
        assert!(order.locate("Sal ordered tea.").is_none());
        assert!(request("what does she like?").is_none());
    }

    #[test]
    fn a_habit_and_a_one_off_order_remain_distinct() {
        let order = request("what does rosa usually order?").unwrap();
        assert!(order.requires_check());
        let sentence = "Rosa’s usual coffee order is a latte.";
        let text = format!("{sentence} Rosa ordered juice yesterday. Bea usually orders tea.");
        assert!(
            matches!(order.screen(&text), Some(Claim::Direct { start, end, .. })
            if &text[start..end] == sentence)
        );
        for body in [
            "Rosa ordered coffee once.",
            "Rosa's brother usually orders coffee.",
            "Rosa usually orders coffee for Bea.",
            "Rosa usually orders coffee. She no longer orders coffee.",
            "Rosa usually orders tea. Rosa always orders coffee.",
            "Rosa's usual tea order is an espresso.",
        ] {
            assert!(order.locate(body).is_none(), "{body}");
        }
    }

    #[test]
    fn a_denial_on_either_side_disputes_the_claim() {
        let likes = request("what food does rosa like?").unwrap();
        assert!(!likes.requires_check());
        assert!(likes.screen("Rosa likes gnocchi.").is_none());
        assert!(matches!(
            likes.screen("Rosa likes coffee."),
            Some(Claim::Review(_))
        ));
        for denial in [
            "Rosa hates rice.",
            "Rosa doesn’t like rice.",
            "She dislikes rice.",
        ] {
            for text in [
                format!("Rosa likes rice. {denial}"),
                format!("{denial} Rosa likes rice."),
            ] {
                assert!(
                    matches!(likes.screen(&text), Some(Claim::Review(_))),
                    "{text}"
                );
            }
        }
        assert!(
            likes
                .locate("Bea dislikes rice. Rosa likes rice.")
                .is_some()
        );
        assert!(request("what does rosa not like?").is_none());
        assert!(!request("what does rosa like?").unwrap().requires_check());
    }
}
