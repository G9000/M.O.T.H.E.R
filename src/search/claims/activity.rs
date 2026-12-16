//! Direct object questions. The subject, action, setting and any requested
//! object type must all belong to the same account.
use super::{Field, TERMS, term_row};

#[derive(Clone, Copy, PartialEq, Eq)]
struct Verb {
    label: &'static str,
    english: &'static str,
    mandarin: &'static str,
    japanese: &'static str,
}

const VERBS: &[Verb] = &[
    Verb {
        label: "purchase",
        english: "buy|buys|bought|purchase|purchased",
        mandarin: "买了|购买了|買了|購買了",
        japanese: "買いました|買った|買います",
    },
    Verb {
        label: "rental",
        english: "rent|rents|rented|lease|leased",
        mandarin: "租了|租用",
        japanese: "レンタルしています|レンタルしました|レンタルした",
    },
    Verb {
        label: "borrowing",
        english: "borrow|borrows|borrowed",
        mandarin: "借了|借阅了|借閱了",
        japanese: "借りました|借りた",
    },
    Verb {
        label: "growing",
        english: "grow|grows|grew|plant|plants|planted",
        mandarin: "种了|種了|种植了|種植了",
        japanese: "育てています|育てている|植えました|植えた",
    },
    Verb {
        label: "learning",
        english: "study|studies|studied|learn|learns|learned|learnt",
        mandarin: "学了|学习了|學了|學習了",
        japanese: "習っています|習っている|勉強しました|学びました",
    },
    Verb {
        label: "teaching",
        english: "teach|teaches|taught",
        mandarin: "教了|教授了",
        japanese: "教えています|教えている|教えました",
    },
    Verb {
        label: "cooking",
        english: "cook|cooks|cooked",
        mandarin: "烹饪了|烹飪了|煮了",
        japanese: "料理しました|調理した",
    },
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Action {
    verb: &'static Verb,
    item: Option<&'static str>,
}

fn after_article(s: &str) -> &str {
    s.strip_prefix("the ").unwrap_or(s)
}

pub(super) fn parse(q: &str) -> Option<(&str, &str, Field)> {
    if let Some((owner, rest)) = q.split_once('在')
        && let Some(property) = rest
            .strip_suffix("什么")
            .or_else(|| rest.strip_suffix("什麼"))
    {
        for verb in VERBS {
            if let Some(place) = verb
                .mandarin
                .split('|')
                .find_map(|v| property.strip_suffix(v))
            {
                return Some((owner, place, Field::Action(Action { verb, item: None })));
            }
        }
    }
    if let Some((owner, rest)) = q.split_once('は')
        && let Some((place, doing)) = rest.split_once("で何を")
    {
        let verb = VERBS.iter().find(|v| {
            v.japanese
                .split('|')
                .any(|x| doing.strip_suffix('か') == Some(x))
        })?;
        return Some((owner, place, Field::Action(Action { verb, item: None })));
    }
    let (what, rest) = q.split_once(" did ").or_else(|| q.split_once(" does "))?;
    let item = match what {
        "what" => None,
        _ => Some(term_row(TERMS, what.strip_prefix("which ")?)?),
    };
    let (who, place) = rest
        .split_once(" at ")
        .or_else(|| rest.split_once(" in "))?;
    let (owner, action) = who.rsplit_once(' ')?;
    let verb = VERBS
        .iter()
        .find(|v| v.english.split('|').any(|s| s == action))?;
    Some((
        owner,
        after_article(place),
        Field::Action(Action { verb, item }),
    ))
}

fn site(text: &str, entry: &str) -> bool {
    entry.split(['\t', '|']).any(|place| {
        text == place
            || (place.starts_with(crate::lexical::spaceless)
                && text.strip_suffix(place).is_some_and(|prefix| {
                    prefix.chars().count() <= 4
                        && prefix.chars().all(crate::lexical::spaceless)
                        && !prefix.contains(['在', '了', '的', '和', '说', '說', '去', '从', '從'])
                }))
    })
}

fn mandarin(rest: &str) -> Option<(&str, &'static Verb, &str)> {
    let rest = rest.strip_prefix('在')?;
    VERBS
        .iter()
        .flat_map(|verb| {
            verb.mandarin.split('|').filter_map(move |v| {
                let (place, value) = rest.split_once(v)?;
                Some((place, verb, value))
            })
        })
        .min_by_key(|(place, _, _)| place.len())
}

impl Action {
    pub(super) fn label(self) -> &'static str {
        self.verb.label
    }

    fn answer(self, text: &str) -> bool {
        if text.is_empty()
            || text.chars().count() > 48
            || text.split_whitespace().count() > 6
            || !text.chars().all(|c| c.is_alphanumeric() || c == ' ')
            || text.contains([
                '没', '沒', '不', '未', '否', '吗', '嗎', '？', '誰', '谁', '在', '的', '了',
            ])
            || [
                "什么",
                "什麼",
                "不知道",
                "不明",
                "あるいは",
                "という",
                "かも",
                "何を",
                "someone",
                "something",
                "nothing",
                "unknown",
                "whether",
                "instead",
                "either",
            ]
            .iter()
            .any(|s| text.contains(s))
        {
            return false;
        }
        self.item.is_none_or(|item| {
            item.split(['\t', '|']).any(|noun| {
                let Some(detail) = text.strip_suffix(noun) else {
                    return false;
                };
                !detail.trim().is_empty()
                    && !matches!(detail, "a " | "an " | "the " | "some ")
                    && (noun.starts_with(crate::lexical::spaceless) || detail.ends_with(' '))
            })
        })
    }

    pub(super) fn confirms(self, text: &str, owner: &str, entry: &str) -> bool {
        let Some(rest) = text.strip_prefix(owner) else {
            return false;
        };
        if let Some(rest) = rest.strip_prefix(' ') {
            let Some((verb, tail)) = rest.split_once(' ') else {
                return false;
            };
            if !self.verb.english.split('|').any(|v| verb == v) {
                return false;
            }
            return tail
                .rsplit_once(" at ")
                .or_else(|| tail.rsplit_once(" in "))
                .is_some_and(|(answer, place)| {
                    entry
                        .split(['\t', '|'])
                        .any(|term| term == after_article(place))
                        && self.answer(answer)
                });
        }
        if let Some((place, what)) = rest.strip_prefix('は').and_then(|s| s.split_once('で')) {
            return site(place, entry)
                && what.rsplit_once('を').is_some_and(|(answer, action)| {
                    self.verb.japanese.split('|').any(|s| s == action) && self.answer(answer)
                });
        }
        let Some((place, verb, object)) = mandarin(rest) else {
            return false;
        };
        if !site(place, entry) {
            return false;
        }
        let mut clauses = object.split(['，', ',']);
        let Some(first) = clauses.next() else {
            return false;
        };
        if self.verb == verb {
            return self.answer(first)
                && !clauses.any(|s| self.verb.mandarin.split('|').any(|v| s.contains(v)));
        }
        // Only an immediate subjectless continuation can inherit the place.
        let Some(next) = clauses.next() else {
            return false;
        };
        let next = ["今年", "去年", "今天", "昨天", "最近", "还", "還"]
            .iter()
            .find_map(|s| next.strip_prefix(s))
            .unwrap_or(next);
        clauses.next().is_none()
            && Action { verb, item: None }.answer(first)
            && self
                .verb
                .mandarin
                .split('|')
                .any(|v| next.strip_prefix(v).is_some_and(|s| self.answer(s)))
    }
}
