//! Bound the number of prompts and tie each suggestion to visible source revisions.
use super::{Reflection, capture, settings};
use crate::{
    error::Result,
    gardening,
    word_forms::{Term, position},
};
use chrono::{Datelike, NaiveDate};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};

struct Account<'a> {
    record: &'a Value,
    id: &'a str,
    date: Option<String>,
    narrative: bool,
    working: bool,
    promise: bool,
}

fn commitment(text: &str) -> bool {
    text.lines().map(str::trim).any(|line| {
        let line = line.to_lowercase().replace('’', "'");
        !line.contains('?')
            && ![
                " if ",
                " unless ",
                " not to ",
                " never promised ",
                "no longer ",
                "already kept",
            ]
            .iter()
            .any(|w| line.contains(w))
            && [
                "i promised myself ",
                "i promise to ",
                "i made a promise to ",
                "i committed to ",
                "i pledged to ",
                "saya berjanji ",
                "我答应自己",
                "我承諾",
                "我承诺",
            ]
            .iter()
            .any(|prefix| line.starts_with(prefix))
    })
}

pub(super) fn retain_topic(
    records: &mut Vec<Value>,
    topic: Option<&str>,
    settings: Option<&settings::Settings>,
) -> Result<()> {
    let Some(topic) = topic.map(str::trim) else {
        return Ok(());
    };
    let tag = topic
        .starts_with('#')
        .then(|| crate::tags::name(topic))
        .transpose()?;
    let normalized = settings::words(topic);
    let names = settings
        .map(|s| s.names(&normalized))
        .filter(|n| (2..=32).contains(&n.len()));
    let literal = topic.to_lowercase();
    let terms = super::super::moments::clue_terms(&literal)
        .map(Term::new)
        .collect::<Vec<_>>();
    records.retain(|r| {
        let mut tags = r["tags"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .chain(
                r["tagAliases"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|v| v["alias"].as_str()),
            );
        if let Some(tag) = &tag {
            return tags.any(|s| s == tag);
        }
        let title = r["title"].as_str().unwrap_or_default();
        let text = capture::search_content(r["content"].as_str().unwrap_or_default());
        let combined =
            format!("{} {} {}", title, text, tags.collect::<Vec<_>>().join(" ")).to_lowercase();
        if let Some(names) = &names {
            let words = format!(" {} ", settings::words(&combined));
            return names
                .iter()
                .any(|name| words.contains(&format!(" {name} ")));
        }
        if terms.is_empty() || terms.iter().all(|t| t.word.chars().count() == 1) {
            return position(&combined, &literal).is_some();
        }
        terms.iter().all(|term| term.find(&combined).is_some())
    });
    Ok(())
}

impl<'a> Account<'a> {
    fn select(record: &'a Value) -> Option<Self> {
        let id = record["id"].as_str()?;
        let working = record["memorySpace"] == "working";
        let narrative = (record["kind"] == "decision" && record["status"] == "confirmed")
            || (record["kind"] == "memory" && !working && record["basis"] != "model_inference");
        if !working
            && ((!narrative && record["kind"] != "memory") || gardening::skip_reflection(record))
        {
            return None;
        }
        let raw = record["content"].as_str().unwrap_or_default();
        let saved = capture::saved(raw);
        let date = record["eventDate"]["value"]
            .as_str()
            .or_else(|| record["capturedEventDate"].as_str())
            .map(str::to_owned)
            .or_else(|| saved.as_ref()?.event_date.map(|date| date.to_string()));
        let promise = narrative
            && record["basis"] == "owner_statement"
            && match &saved {
                Some(s) => !s.has_corrections() && s.user_texts().any(commitment),
                None => !raw.trim_start().starts_with(['{', '[']) && commitment(raw),
            };
        Some(Self {
            record,
            id,
            date,
            narrative,
            working,
            promise,
        })
    }

    fn source(&self, client: bool) -> Value {
        let r = self.record;
        let mut source = json!({"id":self.id, "revision":r["revision"]});
        if client {
            for key in ["kind", "actor", "basis", "title"] {
                if let Some(value) = r.get(key) {
                    source[key] = value.clone();
                }
            }
            source["eventDate"] = json!(self.date);
        }
        source
    }
}

struct Cards<'a> {
    items: Vec<Value>,
    client: Option<&'a Reflection>,
}

impl Cards<'_> {
    fn add(&mut self, kind: &str, title: &str, reason: &str, accounts: &[&Account<'_>]) {
        if self
            .client
            .is_some_and(|r| r.focus.as_deref().is_some_and(|f| f != kind))
        {
            return;
        }
        let mut existing = self.items.iter().filter(|i| i["kind"] == kind);
        if existing.clone().count() >= 3 {
            return;
        }
        let sources = accounts
            .iter()
            .map(|a| a.source(self.client.is_some()))
            .collect::<Vec<_>>();
        if existing.any(|entry| entry["sources"].as_array() == Some(&sources)) {
            return;
        }
        self.items.push(json!({"kind":kind,"title":title,"reason":reason,"basis":"suggested_interpretation","sources":sources}));
    }

    fn finish(mut self, matched: usize) -> Value {
        if let Some(request) = self.client {
            let mut counts = BTreeMap::new();
            let mut prioritized = self
                .items
                .into_iter()
                .map(|item| {
                    let n = counts
                        .entry(item["kind"].as_str().unwrap_or_default().to_owned())
                        .or_insert(0);
                    *n += 1;
                    (*n, item)
                })
                .collect::<Vec<_>>();
            prioritized.sort_by_key(|(n, _)| *n);
            self.items = prioritized
                .into_iter()
                .take(request.limit.unwrap_or(5))
                .map(|(_, item)| item)
                .collect();
        }
        json!({"matched":matched,"items":self.items})
    }
}

fn distinctive(word: &str) -> bool {
    (word.chars().count() >= 5 || word.chars().any(crate::lexical::spaceless))
        && word.chars().any(char::is_alphabetic)
        && !matches!(
            word,
            "about"
                | "after"
                | "again"
                | "before"
                | "being"
                | "first"
                | "garden"
                | "handoff"
                | "learned"
                | "memory"
                | "memories"
                | "notes"
                | "other"
                | "project"
                | "review"
                | "story"
                | "their"
                | "there"
                | "things"
                | "through"
                | "today"
                | "update"
                | "working"
                | "would"
        )
}

fn shared_topics<'a>(
    accounts: &'a [Account<'a>],
    topic: Option<&str>,
) -> Vec<(String, Vec<&'a Account<'a>>)> {
    let mut groups = BTreeMap::<String, Vec<_>>::new();
    for a in accounts.iter().filter(|a| a.narrative) {
        if let Some(topic) = topic {
            groups.entry(topic.trim().to_owned()).or_default().push(a);
            continue;
        }
        for tag in a.record["tags"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            groups.entry(format!("#{tag}")).or_default().push(a);
        }
        let title = settings::words(a.record["title"].as_str().unwrap_or_default());
        for word in title
            .split_whitespace()
            .filter(|s| distinctive(s))
            .collect::<BTreeSet<_>>()
        {
            groups.entry(word.to_owned()).or_default().push(a);
        }
    }
    let mut groups = groups
        .into_iter()
        .filter(|(_, v)| v.len() >= 2)
        .collect::<Vec<_>>();
    groups.sort_by(|(a, x), (b, y)| {
        b.starts_with('#')
            .cmp(&a.starts_with('#'))
            .then(y.len().cmp(&x.len()))
            .then(a.cmp(b))
    });
    let mut seen = BTreeSet::new();
    groups.retain(|(_, v)| seen.insert(v.iter().map(|r| r.id).collect::<Vec<_>>()));
    groups
}

fn patterns(cards: &mut Cards<'_>, rows: &[Account<'_>], topic: Option<&str>) {
    let accounts = rows.iter().filter(|a| !a.working);
    let visible: HashMap<_, _> = accounts.clone().map(|a| (a.id, a)).collect();
    for entry in accounts {
        for target in super::super::spaces::references(entry.record)
            .filter_map(|id| visible.get(id))
            .filter(|r| r.id != entry.id)
            .take(1)
        {
            cards.add(
                "connection",
                "A thread between two accounts",
                "The first record links to the second. What connects them for you?",
                &[entry, target],
            );
        }
    }
    for (name, group) in shared_topics(rows, topic) {
        let reason = if topic.is_some() {
            "These accounts match the topic you chose."
        } else if name.starts_with('#') {
            "These accounts carry the same tag."
        } else {
            "Their titles share a word. It may mean something different in each account."
        };
        let dated = group.iter().copied().filter(|a| {
            a.date.is_some()
                && (a.record["basis"] == "owner_statement" || a.record["kind"] == "decision")
        });
        if let (Some(first), Some(last)) = (
            dated.clone().min_by_key(|a| &a.date),
            dated.max_by_key(|a| &a.date),
        ) && first.date != last.date
        {
            cards.add(
                "change",
                &format!("How do these accounts of {name} compare?"),
                "Compare the earliest and latest event dates in this selection. The accounts may agree.",
                &[first, last],
            );
        }
        let examples = &group[..group.len().min(3)];
        cards.add("theme", &format!("Returning to {name}"), reason, examples);
        let left = group[0];
        if let Some(right) = group.iter().skip(1).find(|b| {
            b.record["title"] != left.record["title"]
                && (b.record["area"] != left.record["area"]
                    || b.record["tags"] != left.record["tags"])
        }) {
            cards.add(
                "connection",
                &format!("Where does {name} connect these stories?"),
                reason,
                &[left, right],
            );
        }
    }
}

fn daily<'a>(choices: &[&'a Account<'a>], index: usize) -> Option<&'a Account<'a>> {
    let stories = choices
        .iter()
        .copied()
        .filter(|a| {
            a.date.is_some()
                || a.promise
                || matches!(
                    a.record["memorySpace"].as_str(),
                    Some("episode" | "preference")
                )
        })
        .collect::<Vec<_>>();
    let pool = if stories.is_empty() {
        choices
    } else {
        &stories
    };
    (!pool.is_empty()).then(|| pool[index % pool.len()])
}

/// Whole years since an event on this calendar day. A leap day comes round on
/// 28 February in the years without one.
fn years_since(date: Option<&str>, day: NaiveDate) -> Option<i32> {
    let date = date?.parse::<NaiveDate>().ok()?;
    let same = (date.month(), date.day()) == (day.month(), day.day())
        || (date.month(), date.day()) == (2, 29)
            && (day.month(), day.day()) == (2, 28)
            && !day.leap_year();
    (same && date.year() < day.year()).then(|| day.year() - date.year())
}

/// Clients ask for these by name. They stay out of the default mix.
fn anniversaries<'a>(
    cards: &mut Cards<'_>,
    rows: &'a [Account<'a>],
    day: NaiveDate,
) -> Vec<&'a str> {
    if cards
        .client
        .is_some_and(|r| r.focus.as_deref() != Some("anniversary"))
    {
        return Vec::new();
    }
    let mut found = rows
        .iter()
        .filter(|a| a.narrative)
        .filter_map(|a| Some((years_since(a.date.as_deref(), day)?, a)))
        .collect::<Vec<_>>();
    found.sort_by_key(|(years, _)| *years);
    found.truncate(3);
    for (years, account) in &found {
        let title = if *years == 1 {
            "One year ago".to_owned()
        } else {
            format!("{years} years ago")
        };
        cards.add(
            "anniversary",
            &title,
            "The event date on this account falls on this day of the year.",
            &[account],
        );
    }
    found.into_iter().map(|(_, a)| a.id).collect()
}

/// Tags drive themes and connections, so offer a few untagged accounts at a time.
/// Clients ask for these by name. They stay out of the default mix.
fn untagged(cards: &mut Cards<'_>, rows: &[Account<'_>]) {
    if cards
        .client
        .is_some_and(|r| r.focus.as_deref() != Some("tags"))
    {
        return;
    }
    let missing = rows
        .iter()
        .filter(|a| a.narrative && a.record["kind"] == "memory")
        .filter(|a| a.record["tags"].as_array().is_none_or(Vec::is_empty))
        .collect::<Vec<_>>();
    if missing.is_empty() {
        return;
    }
    let (title, count) = match missing.len() {
        1 => ("A memory without tags", "One memory here has".to_owned()),
        n => ("Memories without tags", format!("{n} memories here have")),
    };
    cards.add(
        "tags",
        title,
        &format!(
            "{count} no tags. A shared topic tag links related stories and makes them easier to find."
        ),
        &missing[..missing.len().min(6)],
    );
}

pub(super) fn suggest(
    records: &[Value],
    topic: Option<&str>,
    day: NaiveDate,
    recently_read: &[String],
    client: Option<&Reflection>,
) -> Value {
    let rows = records
        .iter()
        .filter_map(Account::select)
        .collect::<Vec<_>>();
    let mut cards = Cards {
        items: Vec::new(),
        client,
    };
    let mut work = rows.iter().filter(|r| r.working).collect::<Vec<_>>();
    work.sort_by_key(|a| match a.record["kind"].as_str() {
        Some("task") => 0,
        Some("action") => 1,
        _ => 2,
    });
    if client.is_none() {
        for a in work.into_iter().take(3) {
            let reason = match a.record["kind"].as_str() {
                Some("task") => "An open task. Check the latest status before resuming.",
                Some("action") => "The outcome is unsettled. Verify it before trying again.",
                _ => "Read the latest note and check its next step.",
            };
            cards.add("continue", "Pick up where you left off", reason, &[a]);
        }
    }
    patterns(&mut cards, &rows, topic);
    for a in &rows {
        if a.promise {
            cards.add(
                "promise",
                "Does this commitment still matter to you?",
                "An account attributed to you mentions a promise. Check whether it was kept, changed or released.",
                &[a],
            );
        }
        if gardening::story_candidate(a.record) {
            cards.add(
                "tend",
                "A moment worth keeping?",
                "A handoff may describe a personal turning point. Check who spoke before deciding whether to keep a separate story.",
                &[a],
            );
        }
    }
    untagged(&mut cards, &rows);
    let returning = anniversaries(&mut cards, &rows, day);
    let mut memories = rows.iter().filter(|r| r.narrative).collect::<Vec<_>>();
    let index = day.num_days_from_ce().unsigned_abs() as usize;
    if client.is_none() {
        let unseen = memories
            .iter()
            .copied()
            .filter(|r| !returning.contains(&r.id))
            .filter(|r| !recently_read.iter().any(|id| id == r.id))
            .collect::<Vec<_>>();
        if let Some(story) = daily(&unseen, index) {
            cards.add(
                "rediscover",
                "One to revisit",
                "Chosen for today from accounts you haven’t opened recently in this tab.",
                &[story],
            );
            if memories.len() > 1 {
                memories.retain(|a| a.id != story.id);
            }
        }
    }
    if memories.iter().any(|a| !returning.contains(&a.id)) {
        memories.retain(|a| !returning.contains(&a.id));
    }
    if let Some(pick) = daily(&memories, index) {
        let prompts = [
            "Which part of this would you keep with you?",
            "What do you notice now, reading it again?",
            "What would you tell your earlier self about this moment?",
            "Has this shaped the way you make decisions now?",
        ];
        cards.add(
            "reflection",
            prompts[index % prompts.len()],
            "A question prompted by this account. Only you can say what it meant.",
            &[pick],
        );
    }
    cards.finish(rows.len())
}
