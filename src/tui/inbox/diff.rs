//! Read-only projections of the candidate and its captured baseline.
use serde::Deserialize;
use serde_json::Value;

pub(super) fn append_changes(lines: &mut Vec<String>, before: &Value, after: &Value) {
    if before.is_null() {
        let start = lines.len();
        for key in ["references", "sources"] {
            append_link_changes(lines, key, &Value::Null, &after[key]);
        }
        if start != lines.len() {
            lines.push(String::new());
        }
        return;
    }
    lines.push("Changes to the record at capture".into());
    let mut unchanged = Vec::new();
    for (key, label) in [
        ("title", "Title"),
        ("content", "Content"),
        ("kind", "Kind"),
        ("status", "Status"),
        ("basis", "Basis"),
        ("tags", "Tags"),
        ("tagAliases", "Tag aliases"),
        ("references", "Related records"),
        ("sources", "Source links"),
    ] {
        if before.get(key).is_none() && after.get(key).is_none() {
            continue;
        }
        if before[key] == after[key] {
            unchanged.push(label);
            continue;
        }
        match key {
            "references" | "sources" => append_link_changes(lines, key, &before[key], &after[key]),
            "tags" | "tagAliases" => lines.push(format!(
                "{label} changed from {} to {}",
                before[key], after[key]
            )),
            "content" => {
                // Full text follows in the two snapshots. For long passages, show where
                // the change begins instead of repeating the start of each document.
                let previous = before[key].as_str().unwrap_or_default();
                let proposed = after[key].as_str().unwrap_or_default();
                if let (Some(a), Some(b)) = (selected(previous), selected(proposed)) {
                    let changed = [
                        ("original passages", a.originals != b.originals),
                        ("source reference", a.source_ref != b.source_ref),
                        ("event date", a.event_date != b.event_date),
                        ("memory space", a.memory_space != b.memory_space),
                        ("capture time", a.captured_at != b.captured_at),
                        ("summary", a.summary != b.summary),
                        ("why it mattered", a.why_it_mattered != b.why_it_mattered),
                        ("corrections", a.corrections != b.corrections),
                    ]
                    .into_iter()
                    .filter_map(|(label, changed)| changed.then_some(label))
                    .collect::<Vec<_>>();
                    if changed.is_empty() {
                        lines.push("Content formatting changed.".into());
                    } else {
                        lines.push(format!(
                            "Changed in selected conversation: {}",
                            changed.join(", ")
                        ));
                    }
                } else {
                    lines.push("Content changed".into());
                    let same = previous
                        .chars()
                        .zip(proposed.chars())
                        .take_while(|(a, b)| a == b)
                        .count();
                    let start = same.saturating_sub(20);
                    for (label, text) in [("Before", previous), ("After", proposed)] {
                        let prefix = if start == 0 { "" } else { "\u{2026}" };
                        let tail: String = text.chars().skip(start).collect();
                        lines.push(format!("  {label}: {prefix}{}", super::fit_line(&tail, 96)));
                    }
                }
            }
            _ => lines.push(format!(
                "{label} changed from {} to {}",
                before[key].as_str().unwrap_or("(absent)"),
                after[key].as_str().unwrap_or("(absent)")
            )),
        }
    }
    if !unchanged.is_empty() {
        lines.push(format!("Unchanged: {}", unchanged.join(", ")));
    }
    lines.push(String::new());
}

fn append_link_changes(lines: &mut Vec<String>, key: &str, before: &Value, after: &Value) {
    let label = if key == "sources" {
        "source link"
    } else {
        "related record"
    };
    let mut remaining = before
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .collect::<Vec<_>>();
    let mut previous_index = None;
    let mut reordered = false;
    let describe = |v: &Value| {
        if let Some(id) = v.as_str() {
            id.to_owned()
        } else {
            format!("{} ({})", super::value(v, "label"), super::value(v, "uri"))
        }
    };
    for v in after.as_array().into_iter().flatten() {
        if let Some(position) = remaining.iter().position(|(_, old)| *old == v) {
            let (index, _) = remaining.remove(position);
            reordered |= previous_index.is_some_and(|prior| index < prior);
            previous_index = Some(index);
        } else {
            lines.push(format!("Added {label}: {}", describe(v)));
        }
    }
    for (_, v) in remaining {
        lines.push(format!("Removed {label}: {}", describe(v)));
    }
    if reordered {
        lines.push(format!("Changed order of retained {label}s."));
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Selected {
    format: String,
    originals: Vec<Passage>,
    captured_at: String,
    event_date: Option<String>,
    memory_space: Option<String>,
    source_ref: Option<String>,
    summary: Option<Note>,
    why_it_mattered: Option<Note>,
    #[serde(default)]
    corrections: Vec<Note>,
}

#[derive(Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Passage {
    speaker: String,
    author: Option<String>,
    spoken_at: Option<String>,
    text: String,
}

#[derive(Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Note {
    author: String,
    text: String,
}

fn selected(content: &str) -> Option<Selected> {
    if !content.trim_start().starts_with('{') {
        return None;
    }
    let source: Selected = serde_json::from_str(content).ok()?;
    (source.format == "mother.selected-conversation.v1" && !source.originals.is_empty())
        .then_some(source)
}

pub(super) fn append_content(lines: &mut Vec<String>, content: &str) {
    let Some(source) = selected(content) else {
        lines.push(content.into());
        return;
    };
    if let Some(reference) = source.source_ref {
        lines.push(format!("Source reference: {reference}"));
    }
    if let Some(date) = source.event_date {
        lines.push(format!("Event date: {date}"));
    }
    if let Some(space) = source.memory_space {
        lines.push(format!("Memory space · {space}"));
    }
    lines.push(format!("Captured at: {}", source.captured_at));
    lines.push("Original passages".into());
    for passage in source.originals {
        let mut speaker = match passage.author {
            Some(author) => format!("{author} ({})", passage.speaker),
            None => passage.speaker,
        };
        if let Some(date) = passage.spoken_at {
            speaker.push_str(&format!(" at {date}"));
        }
        lines.push(speaker);
        lines.extend(passage.text.split('\n').map(|line| format!("  {line}")));
    }
    for (label, note) in [
        ("Summary", source.summary),
        ("Why it mattered", source.why_it_mattered),
    ] {
        if let Some(note) = note {
            lines.push(format!("{label} by {}", note.author));
            lines.extend(note.text.split('\n').map(|line| format!("  {line}")));
        }
    }
    for note in source.corrections {
        lines.push(format!("Correction by {}", note.author));
        lines.extend(note.text.split('\n').map(|line| format!("  {line}")));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn compares_fields_and_each_link_against_the_captured_record() {
        let before = json!({
            "kind":"memory", "status":"active", "basis":"model_inference", "title":"Dress rehearsal",
            "content": format!("{} morning", "long lead ".repeat(24)),
            "sources":[{"label":"Calendar","uri":"https://example.test/old"}],
            "references":["shared","old"]
        });
        let mut after = before.clone();
        after["basis"] = json!("source");
        after["content"] = json!(format!("{} evening", "long lead ".repeat(24)));
        after["references"] = json!(["shared", "new"]);
        after["sources"] = json!([{"label":"Calendar","uri":"https://example.test/new"}]);
        let mut lines = Vec::new();
        append_changes(&mut lines, &before, &after);
        let text = lines.join("\n");
        for expected in [
            "Basis changed from model_inference to source",
            "morning",
            "evening",
            "Added source link: Calendar (https://example.test/new)",
            "Removed source link: Calendar (https://example.test/old)",
            "Added related record: new",
            "Removed related record: old",
            "Unchanged: Title, Kind, Status",
        ] {
            assert!(text.contains(expected), "{expected}: {text}");
        }
        assert!(!text.contains("related record: shared"));
    }

    #[test]
    fn new_record_marks_its_links_as_additions() {
        let mut lines = Vec::new();
        append_changes(
            &mut lines,
            &Value::Null,
            &json!({"references":["brief"],"sources":[{"label":"Transcript","uri":"https://example.test/chat"}]}),
        );
        assert!(lines.contains(&"Added related record: brief".into()));
        assert!(
            lines.contains(&"Added source link: Transcript (https://example.test/chat)".into())
        );
    }

    #[test]
    fn retained_links_can_be_reordered_and_duplicates_removed() {
        let mut lines = vec![];
        append_link_changes(
            &mut lines,
            "references",
            &json!(["a", "b", "a"]),
            &json!(["b", "a"]),
        );
        assert_eq!(
            lines,
            [
                "Removed related record: a",
                "Changed order of retained related records."
            ]
        );
    }

    #[test]
    fn selected_source_separates_original_notes_and_dates_and_preserves_unknown_content() {
        let mut selection = json!({
            "format":"mother.selected-conversation.v1","originals":[{"speaker":"user","author":"Rae","text":"First line\nSecond line","spokenAt":"2026-04-10"}],
            "sourceRef":"test excerpt","eventDate":"2026-03-14","capturedAt":"2026-04-11",
            "summary":{"author":"Mika","text":"An account."},"whyItMattered":{"author":"Rae","text":"A reason."}
        });
        let before = json!({"content":selection.to_string()});
        let mut lines = vec![];
        append_content(&mut lines, &selection.to_string());
        assert_eq!(
            lines,
            [
                "Source reference: test excerpt",
                "Event date: 2026-03-14",
                "Captured at: 2026-04-11",
                "Original passages",
                "Rae (user) at 2026-04-10",
                "  First line",
                "  Second line",
                "Summary by Mika",
                "  An account.",
                "Why it mattered by Rae",
                "  A reason."
            ]
        );
        selection["summary"]["text"] = json!("A correction.");
        selection["eventDate"] = json!("2026-03-15");
        lines.clear();
        append_changes(
            &mut lines,
            &before,
            &json!({"content":selection.to_string()}),
        );
        assert!(lines.contains(&"Changed in selected conversation: event date, summary".into()));

        selection["memorySpace"] = json!("episode");
        lines.clear();
        append_content(&mut lines, &selection.to_string());
        assert!(lines.contains(&"Memory space · episode".to_string()));

        selection["originals"][0]["unknownField"] = json!("unrecognized provenance");
        lines.clear();
        append_content(&mut lines, &selection.to_string());
        assert_eq!(lines, [selection.to_string()]);
    }
}
