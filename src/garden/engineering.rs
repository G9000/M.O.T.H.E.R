//! A reading preference, never a grant, retraction or change to the stored record.
use crate::memory_controls::Area;
use serde_json::Value;

fn ticket(title: &str) -> bool {
    title.split_whitespace().any(|word| {
        let Some((key, number)) = word
            .trim_matches(|c: char| !c.is_ascii_alphanumeric())
            .split_once('-')
        else {
            return false;
        };
        (2..=10).contains(&key.len())
            && !matches!(key, "COVID" | "ICD" | "DSM" | "ISBN")
            && key.bytes().all(|c| c.is_ascii_uppercase())
            && !number.is_empty()
            && number.bytes().all(|c| c.is_ascii_digit())
    })
}

fn has_word(text: &str, words: &[&str]) -> bool {
    text.split(|c: char| !c.is_alphanumeric())
        .any(|word| words.contains(&word))
}

fn tooling(text: &str) -> bool {
    const TERMS: &[&str] = &[
        "rust compiler",
        "compiler error",
        "compilation error",
        "mcp bridge",
        "mcp server",
        "mcp tunnel",
        "pull request",
        "origin/main",
        "cargo test",
        "cargo build",
        "cargo check",
        "git push",
        "git status",
        "npm run",
        "bun run",
        "ci pipeline",
        "git commit",
        "github actions",
        "merged to main",
        "merged into main",
        "pushed to main",
    ];
    if has_word(text, &["github", "clippy", "rustc"])
        || TERMS.iter().any(|term| text.contains(term))
    {
        return true;
    }
    // PR #42, PR42, and PR 42. Require a word boundary before PR.
    text.match_indices("pr").any(|(at, _)| {
        !text[..at].ends_with(char::is_alphanumeric)
            && text[at + 2..]
                .trim_start()
                .trim_start_matches('#')
                .starts_with(|c: char| c.is_ascii_digit())
    })
}

fn operation(text: &str) -> bool {
    has_word(
        text,
        &[
            "fix",
            "fixed",
            "fixes",
            "repair",
            "repaired",
            "merge",
            "merged",
            "push",
            "pushed",
            "deploy",
            "deployed",
            "deployment",
            "restarted",
            "restart",
            "reconnect",
            "reconnected",
            "updated",
            "verified",
            "passed",
            "failed",
            "closed",
            "restored",
            "rebuilt",
            "upgraded",
            "reinstalled",
            "rollback",
            "reverted",
            "released",
        ],
    )
}

fn personal(text: &str) -> bool {
    has_word(
        text,
        &[
            "felt",
            "feeling",
            "proud",
            "pride",
            "celebrated",
            "celebrating",
            "remembered",
            "nervous",
            "relieved",
            "relief",
            "laughed",
            "cried",
            "excited",
            "joy",
            "grateful",
            "scared",
            "family",
            "friend",
            "friends",
            "interview",
            "dream",
            "childhood",
            "happy",
            "dinner",
            "birthday",
            "afraid",
            "anxious",
            "heartbroken",
        ],
    ) || [
        "my first",
        "your first",
        "her first",
        "his first",
        "meant to me",
        "meant to you",
        "how i ",
        "i was exhausted",
        "you were exhausted",
        "she was exhausted",
        "he was exhausted",
    ]
    .iter()
    .any(|phrase| text.contains(phrase))
}

// Handoffs often put the actual build and verification notes in the work
// fields. Ordinary memories never go through these project-specific checks.
fn project_log(record: &Value, title: &str, body: &str) -> bool {
    let completed = record["completed"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let has_ticket = ticket(record["title"].as_str().unwrap_or_default());
    let mut notes = std::iter::once(record["nextStep"].as_str().unwrap_or_default())
        .chain(completed.iter().filter_map(Value::as_str));
    let developer_note = |s: &str| {
        tooling(s)
            || has_word(
                s,
                &[
                    "worktree",
                    "repo",
                    "repository",
                    "frontend",
                    "backend",
                    "cli",
                    "api",
                    "sdk",
                    "mcp",
                    "npm",
                    "schema",
                    "ci",
                    "vercel",
                    "deployment",
                    "localhost",
                    "codebase",
                    "lint",
                    "ui",
                    "autostart",
                    "git",
                    "refactor",
                    "refactored",
                    "builds",
                    "cron",
                    "webhook",
                    "runtime",
                    "refactoring",
                ],
            )
            || s.split(|c: char| !c.is_ascii_alphanumeric()).any(|part| {
                matches!(part.len(), 7..=12 | 40)
                    && part.bytes().all(|b| b.is_ascii_hexdigit())
                    && part.bytes().any(|b| b.is_ascii_digit())
                    && part.bytes().any(|b| b.is_ascii_alphabetic())
            })
    };
    let workflow = |s: &str| {
        has_word(
            s,
            &[
                "workflow",
                "implementation",
                "audit",
                "verification",
                "verified",
                "backfilled",
                "rollback",
                "integration",
                "pushed",
            ],
        )
    };
    let task_report = !completed.is_empty()
        && (workflow(title) || workflow(body) || has_word(title, &["review"]));
    let decision = record["kind"] == "decision";
    (has_ticket && (!completed.is_empty() || decision))
        || task_report
        || (decision
            && has_word(body, &["codex", "linear"])
            && (workflow(body) || has_word(body, &["review"])))
        || developer_note(title)
        || developer_note(body)
        || notes.any(|note| developer_note(&note.to_ascii_lowercase()))
}

/// Filter operational reports after access and source checks. Never infer intent from
/// an agent's name or a programming language alone. Prefer explicit owner labels.
pub(super) fn show(record: &Value, area: Area) -> bool {
    if matches!(area, Area::Personal | Area::Mixed) {
        return true;
    }
    let raw = record["title"].as_str().unwrap_or_default();
    let title = raw.to_ascii_lowercase();
    let content = record["content"].as_str().unwrap_or_default();
    let handoff = record["kind"] == "checkpoint";
    let project = handoff || record["kind"] == "decision";
    let technical_title = tooling(&title);
    let milestone = "verified repository milestone";
    let report = (technical_title && (handoff || operation(&title)))
        || content
            .get(..milestone.len())
            .is_some_and(|s| s.eq_ignore_ascii_case(milestone));
    if !report && !project && !technical_title {
        return true;
    }
    let body = crate::capture::search_content(content).to_ascii_lowercase();
    if project && project_log(record, &title, &body) {
        // Status reports can mention an interview feature or exhausted retries.
        // Look for a person's experience, not an isolated subject or adjective.
        return [&title, &body].into_iter().any(|text| {
            personal(text)
                && has_word(
                    text,
                    &[
                        "i", "we", "you", "she", "he", "they", "my", "our", "your", "her", "his",
                        "their",
                    ],
                )
        });
    }
    !(report || (technical_title && operation(&body))) || personal(&title) || personal(&body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn handoff_evidence_belongs_to_the_project_record_only() {
        let mut r = json!({"kind":"checkpoint","title":"APP-12 coverage","content":"Ready for review.",
            "completed":["Reviewed the change."]});
        assert!(!show(&r, Area::Unclassified));
        r["title"] = json!("The follow-up");
        assert!(show(&r, Area::Unclassified));
        r["nextStep"] = json!("Run cargo test again.");
        assert!(!show(&r, Area::Unclassified));
        r["nextStep"] = json!("Check the captions.");
        r["completed"] = json!(["Rebased on 73de53b."]);
        assert!(!show(&r, Area::Unclassified));
        r["content"] = json!("Retry budget exhausted. The interview UI passed tests.");
        assert!(!show(&r, Area::Unclassified));
        r["content"] = json!("I felt relieved after the launch.");
        assert!(show(&r, Area::Unclassified));
        r["kind"] = json!("memory");
        r["content"] = json!("I learned Rust while working on APP-12.");
        assert!(show(&r, Area::Unclassified));
    }

    #[test]
    fn distinguishes_reports_from_experiences_independent_of_writer() {
        for (title, body, keep) in [
            ("MCP bridge restarted", "Connection verified.", false),
            ("Rust compiler fix", "Build passed.", false),
            ("MCP bridge restarted", "Retries exhausted.", false),
            ("MCP bridge restarted", "I was exhausted after that.", true),
            ("PR #218 merged", "Merged to main.", false),
            (
                "Garden shipped",
                "VERIFIED REPOSITORY MILESTONE AS OF TODAY",
                false,
            ),
            ("My first PR #218 merged", "What a day.", true),
            (
                "The interview",
                "We talked about a Rust compiler fix.",
                true,
            ),
            ("Rust compiler skills", "Learning to use Rust.", true),
            ("Repaired the bridge", "Crossing the river.", true),
            ("Fixed my bike", "Ready for the commute.", true),
        ] {
            let record = json!({"actor":"codex","kind":"memory","title":title,"content":body});
            assert_eq!(show(&record, Area::Unclassified), keep, "{title}");
            assert!(show(&record, Area::Personal));
        }
    }
}
