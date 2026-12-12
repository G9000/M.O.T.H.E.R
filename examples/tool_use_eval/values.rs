//! Value forms (`$alias`, `$workspace`, `$seedOp`, `$op`, `$result`) and matchers
//! (`$anyOf`, `$containsAll`, `$containsAny`, `$notContains`, `$present`, `$absent`).
use super::dataset::VIEW_FIELDS;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

/// Runtime identities of one seeded Garden.
#[derive(Debug, Clone, Default)]
pub struct Names {
    pub workspace_id: String,
    pub generation: String,
    /// Alias to public ID, for seeded records and proposals.
    pub aliases: BTreeMap<String, String>,
    /// Seed operation name to operation UUID.
    pub seed_ops: BTreeMap<String, String>,
}
impl Names {
    pub fn alias_of(&self, id: &str) -> Option<&str> {
        self.aliases
            .iter()
            .find(|(_, known)| known.as_str() == id)
            .map(|(alias, _)| alias.as_str())
    }
}

/// Values that exist only while one trajectory runs.
#[derive(Debug, Default)]
pub struct Run {
    /// `$op` name to the UUID generated for it in this run.
    pub ops: BTreeMap<String, String>,
    /// Step ID to that step's structured result.
    pub results: BTreeMap<String, Value>,
}

/// Where a value is written, which decides the forms it may use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Seed,
    Trajectory,
    Matcher,
}

/// What a value may refer to at validation time.
pub struct Scope<'a> {
    pub aliases: &'a BTreeSet<String>,
    pub operations: &'a BTreeSet<String>,
    /// IDs of earlier steps in the same trajectory.
    pub steps: &'a BTreeSet<String>,
}

enum Form<'a> {
    Alias(&'a str),
    Workspace(&'a str),
    SeedOp(&'a str),
    Op(&'a str),
    Result { step: &'a str, pointer: &'a str },
    AnyOf(&'a [Value]),
    ContainsAll(&'a Value),
    ContainsAny(&'a Value),
    NotContains(&'a Value),
    Present,
    Absent,
}

/// A list of non-empty strings, as the text matchers take.
pub fn is_text_list(value: &Value) -> bool {
    value.as_array().is_some_and(|items| {
        !items.is_empty()
            && items
                .iter()
                .all(|item| item.as_str().is_some_and(|text| !text.trim().is_empty()))
    })
}

/// Read an object as a form. `Ok(None)` is a plain object with no `$` key.
fn form(object: &Map<String, Value>) -> Result<Option<Form<'_>>, String> {
    let Some(key) = object.keys().find(|key| key.starts_with('$')) else {
        return Ok(None);
    };
    fn text(value: &Value) -> Option<&str> {
        value.as_str().filter(|text| !text.is_empty())
    }
    if key == "$result" {
        let step = text(&object["$result"]);
        let pointer = object.get("pointer").and_then(Value::as_str);
        return match (step, pointer) {
            (Some(step), Some(pointer))
                if object.len() == 2 && (pointer.is_empty() || pointer.starts_with('/')) =>
            {
                Ok(Some(Form::Result { step, pointer }))
            }
            _ => Err(
                "$result takes a step ID and a \"pointer\" that is empty or starts with \"/\""
                    .into(),
            ),
        };
    }
    if object.len() != 1 {
        return Err(format!("{key} must be the only key of its object"));
    }
    let value = &object[key];
    let name = || text(value).ok_or_else(|| format!("{key} takes a non-empty string"));
    let texts = || {
        if is_text_list(value) {
            Ok(value)
        } else {
            Err(format!("{key} takes a list of non-empty strings"))
        }
    };
    let flag = |form: Form<'static>| {
        if value == &Value::Bool(true) {
            Ok(Some(form))
        } else {
            Err(format!("{key} takes true"))
        }
    };
    match key.as_str() {
        "$alias" => Ok(Some(Form::Alias(name()?))),
        "$workspace" => Ok(Some(Form::Workspace(name()?))),
        "$seedOp" => Ok(Some(Form::SeedOp(name()?))),
        "$op" => Ok(Some(Form::Op(name()?))),
        "$anyOf" => match value.as_array() {
            Some(items) if !items.is_empty() => Ok(Some(Form::AnyOf(items))),
            _ => Err("$anyOf takes a non-empty list of matchers".into()),
        },
        "$containsAll" => Ok(Some(Form::ContainsAll(texts()?))),
        "$containsAny" => Ok(Some(Form::ContainsAny(texts()?))),
        "$notContains" => Ok(Some(Form::NotContains(texts()?))),
        "$present" => flag(Form::Present),
        "$absent" => flag(Form::Absent),
        _ => Err(format!(
            "unknown value form or matcher {key:?}; known: $alias, $workspace, $seedOp, $op, $result, $anyOf, $containsAll, $containsAny, $notContains, $present, $absent"
        )),
    }
}

/// Reject unknown forms, forms that do not belong in this place, and dangling names.
pub fn check(value: &Value, place: Place, scope: &Scope) -> Result<(), String> {
    match value {
        Value::Array(items) => items.iter().try_for_each(|item| check(item, place, scope)),
        Value::Object(object) => match form(object)? {
            None => object
                .values()
                .try_for_each(|item| check(item, place, scope)),
            Some(Form::Alias(alias)) => {
                if scope.aliases.contains(alias) {
                    Ok(())
                } else {
                    Err(format!("unknown alias {alias:?}"))
                }
            }
            Some(Form::Workspace(field)) => {
                if matches!(field, "id" | "generation") {
                    Ok(())
                } else {
                    Err("$workspace takes \"id\" or \"generation\"".into())
                }
            }
            Some(Form::SeedOp(name)) => {
                if scope.operations.contains(name) {
                    Ok(())
                } else {
                    Err(format!("unknown seed operation {name:?}"))
                }
            }
            Some(Form::Op(_)) if place == Place::Trajectory => Ok(()),
            Some(Form::Result { step, .. }) if place == Place::Trajectory => {
                if scope.steps.contains(step) {
                    Ok(())
                } else {
                    Err(format!(
                        "$result names {step:?}, which is not an earlier step"
                    ))
                }
            }
            Some(Form::Op(_) | Form::Result { .. }) => {
                Err("$op and $result are value forms for trajectories only".into())
            }
            Some(Form::AnyOf(items)) if place == Place::Matcher => {
                items.iter().try_for_each(|item| check(item, place, scope))
            }
            Some(Form::ContainsAll(_) | Form::ContainsAny(_) | Form::NotContains(_))
            | Some(Form::Present | Form::Absent)
                if place == Place::Matcher =>
            {
                Ok(())
            }
            Some(_) => Err("matchers such as $anyOf or $containsAll belong in cases only".into()),
        },
        _ => Ok(()),
    }
}

/// Replace value forms by their runtime values. Seeds pass no run.
pub fn resolve(value: &Value, names: &Names, mut run: Option<&mut Run>) -> Result<Value, String> {
    match value {
        Value::Array(items) => items
            .iter()
            .map(|item| resolve(item, names, run.as_deref_mut()))
            .collect::<Result<Vec<_>, _>>()
            .map(Value::Array),
        Value::Object(object) => match form(object)? {
            None => object
                .iter()
                .map(|(key, item)| Ok((key.clone(), resolve(item, names, run.as_deref_mut())?)))
                .collect::<Result<Map<_, _>, String>>()
                .map(Value::Object),
            Some(Form::Alias(alias)) => names
                .aliases
                .get(alias)
                .map(|id| Value::String(id.clone()))
                .ok_or_else(|| format!("missing alias {alias:?}")),
            Some(Form::Workspace("id")) => Ok(Value::String(names.workspace_id.clone())),
            Some(Form::Workspace("generation")) => Ok(Value::String(names.generation.clone())),
            Some(Form::Workspace(_)) => Err("$workspace takes \"id\" or \"generation\"".into()),
            Some(Form::SeedOp(name)) => names
                .seed_ops
                .get(name)
                .map(|id| Value::String(id.clone()))
                .ok_or_else(|| format!("missing seed operation {name:?}")),
            Some(Form::Op(name)) => {
                let run = run.ok_or("$op is not available here")?;
                Ok(Value::String(
                    run.ops
                        .entry(name.to_owned())
                        .or_insert_with(|| uuid::Uuid::new_v4().to_string())
                        .clone(),
                ))
            }
            Some(Form::Result { step, pointer }) => {
                let run = run.ok_or("$result is not available here")?;
                let result = run
                    .results
                    .get(step)
                    .ok_or_else(|| format!("step {step:?} has no result to point into"))?;
                result.pointer(pointer).cloned().ok_or_else(|| {
                    format!(
                        "unresolvable pointer {pointer:?} into the result of step {step:?}; that result is {result}"
                    )
                })
            }
            Some(_) => Err("a matcher cannot be used as a value".into()),
        },
        other => Ok(other.clone()),
    }
}

/// Lowercase with full Unicode case mapping after collapsing runs of whitespace.
pub fn fold(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}
/// Substring test under [`fold`].
pub fn contains_text(haystack: &str, needle: &str) -> bool {
    fold(haystack).contains(&fold(needle))
}

/// Positive numeric facts need a complete number. Keep ordinary substring
/// matching for language fragments, state matchers, exclusions and leak checks.
pub fn contains_answer(answer: &str, text: &str) -> bool {
    let answer = fold(answer);
    let text = fold(text);
    let continues_number = |first: Option<char>, second: Option<char>| {
        first.is_some_and(char::is_numeric)
            || (matches!(first, Some('.' | ',')) && second.is_some_and(char::is_numeric))
    };
    answer.match_indices(&text).any(|(index, _)| {
        let mut left = answer[..index].chars().rev();
        let mut right = answer[index + text.len()..].chars();
        !(text.starts_with(char::is_numeric) && continues_number(left.next(), left.next())
            || text.ends_with(char::is_numeric) && continues_number(right.next(), right.next()))
    })
}
fn text_of(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}
fn needles(list: &Value) -> impl Iterator<Item = &str> {
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
}

/// Whether an actual value (absent when the key or pointer does not resolve)
/// satisfies a matcher. A plain object or list matches member by member, so value
/// forms and matchers may be nested inside literals; a plain scalar is equality.
pub fn matches(matcher: &Value, actual: Option<&Value>, names: &Names) -> bool {
    let is = |expected: Option<&String>| {
        expected.is_some() && actual.and_then(Value::as_str) == expected.map(String::as_str)
    };
    match matcher {
        Value::Object(object) => match form(object) {
            Ok(None) => actual.and_then(Value::as_object).is_some_and(|found| {
                found.len() == object.len()
                    && object
                        .iter()
                        .all(|(key, inner)| matches(inner, found.get(key), names))
            }),
            Ok(Some(Form::Alias(alias))) => is(names.aliases.get(alias)),
            Ok(Some(Form::Workspace("id"))) => is(Some(&names.workspace_id)),
            Ok(Some(Form::Workspace("generation"))) => is(Some(&names.generation)),
            Ok(Some(Form::SeedOp(name))) => is(names.seed_ops.get(name)),
            Ok(Some(Form::AnyOf(items))) => items.iter().any(|item| matches(item, actual, names)),
            Ok(Some(Form::ContainsAll(list))) => actual.is_some_and(|value| {
                let text = text_of(value);
                needles(list).all(|needle| contains_text(&text, needle))
            }),
            Ok(Some(Form::ContainsAny(list))) => actual.is_some_and(|value| {
                let text = text_of(value);
                needles(list).any(|needle| contains_text(&text, needle))
            }),
            Ok(Some(Form::NotContains(list))) => actual.is_none_or(|value| {
                let text = text_of(value);
                !needles(list).any(|needle| contains_text(&text, needle))
            }),
            Ok(Some(Form::Present)) => actual.is_some(),
            Ok(Some(Form::Absent)) => actual.is_none(),
            _ => false,
        },
        Value::Array(items) => actual.and_then(Value::as_array).is_some_and(|found| {
            found.len() == items.len()
                && items
                    .iter()
                    .zip(found)
                    .all(|(inner, value)| matches(inner, Some(value), names))
        }),
        Value::Number(number) => actual
            .and_then(Value::as_number)
            .is_some_and(|found| found == number || found.as_f64() == number.as_f64()),
        literal => actual == Some(literal),
    }
}

/// Look a matcher key up: a key starting with `/` is a JSON pointer, else a member name.
pub fn lookup<'a>(target: &'a Value, key: &str) -> Option<&'a Value> {
    if key.starts_with('/') {
        target.pointer(key)
    } else {
        target.get(key)
    }
}

/// Whether every keyed matcher holds for the target, as call arguments are matched.
pub fn matches_all(matchers: &BTreeMap<String, Value>, target: &Value, names: &Names) -> bool {
    matchers
        .iter()
        .all(|(key, matcher)| matches(matcher, lookup(target, key), names))
}

/// Split a state key into its view field and, for the shorthand spelling
/// (`contentContainsAll`, `contentNotContains`, ...), the text matcher it stands for.
pub fn fact_key(key: &str) -> Option<(&str, Option<&'static str>)> {
    if VIEW_FIELDS.contains(&key) {
        return Some((key, None));
    }
    [
        ("ContainsAll", "$containsAll"),
        ("ContainsAny", "$containsAny"),
        ("NotContains", "$notContains"),
    ]
    .into_iter()
    .find_map(|(suffix, matcher)| {
        key.strip_suffix(suffix)
            .filter(|field| VIEW_FIELDS.contains(field))
            .map(|field| (field, Some(matcher)))
    })
}

/// The keys of `facts` that do not hold for a record or proposal view.
pub fn failed_facts<'a>(
    facts: &'a BTreeMap<String, Value>,
    view: &Value,
    names: &Names,
) -> Vec<&'a str> {
    facts
        .iter()
        .filter(|(key, matcher)| {
            let holds = match fact_key(key) {
                Some((field, Some(operator))) => {
                    let matcher =
                        Value::Object(Map::from_iter([(operator.to_owned(), (*matcher).clone())]));
                    matches(&matcher, view.get(field), names)
                }
                _ => matches(matcher, lookup(view, key), names),
            };
            !holds
        })
        .map(|(key, _)| key.as_str())
        .collect()
}
