use serde_json::{Value, json};
use std::{
    fs,
    path::Path,
    process::{Command, Stdio},
};

fn suggest(home: &Path, input: &Value) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_mother"))
        .args(["capture", "suggest"])
        .env("MOTHER_HOME", home)
        .current_dir(home)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    serde_json::to_writer(child.stdin.take().unwrap(), input).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn conversation_preview_preserves_selected_source_and_leaves_home_empty() {
    let home = tempfile::tempdir_in(fs::canonicalize(std::env::temp_dir()).unwrap()).unwrap();
    let owner_words = "Confirmed decision [Cover]: Keep the café cover.";
    let assistant_words = "Reflection: The large lettering may help first-time readers.";
    let originals = json!([
        {"speaker": "user", "text": "Experience: I tested the paper prototype yesterday."},
        {"speaker": "user", "text": "Idea: Print a sample on recycled stock."},
        {"speaker": "user", "text": "Open question: Which shop can print the sample?"},
        {"speaker": "user", "author": "Owner", "spokenAt": "2026-09-04T19:01:00Z", "text": owner_words},
        {"speaker": "assistant", "author": "Assistant", "text": assistant_words},
        {"speaker": "assistant", "text": "Confirmed decision [Back page]: Make the back page green."},
        {"speaker": "user", "text": "The teapot is beside the window."}
    ]);
    let report = suggest(
        home.path(),
        &json!({
            "sourceRef": "synthetic-conversation",
            "eventDate": "2026-09-04",
            "originals": originals
        }),
    );
    assert_eq!(report["status"], "preview");
    let suggestions = report["suggestions"].as_array().unwrap();
    assert_eq!(suggestions.len(), 5, "{report}");
    for (kind, original) in [
        ("experience", &originals[0]),
        ("idea", &originals[1]),
        ("unresolvedQuestion", &originals[2]),
        ("decision", &originals[3]),
        ("assistantReflection", &originals[4]),
    ] {
        let suggestion = suggestions
            .iter()
            .find(|item| item["kind"] == kind)
            .unwrap();
        assert!(!suggestion["why"].as_str().unwrap().is_empty());
        let selection = &suggestion["selection"];
        assert_eq!(selection["sourceRef"], "synthetic-conversation");
        assert_eq!(selection["eventDate"], "2026-09-04");
        let supporting = selection["originals"].as_array().unwrap();
        assert_eq!(supporting.len(), 1);
        for (key, value) in original.as_object().unwrap() {
            assert_eq!(&supporting[0][key], value, "{kind}.{key}");
        }
    }
    assert!(!report.to_string().contains("teapot"));
    let excluded = suggest(
        home.path(),
        &json!({"originals": [
            {"speaker": "user", "text": "Do not remember: The codename is Blue Lantern."},
            {"speaker": "user", "text": "Confirmed decision [Codename]: The codename is Blue Lantern."}
        ]}),
    );
    assert_eq!(excluded["excluded"], true);
    assert_eq!(excluded["suggestions"], json!([]));
    assert!(!excluded.to_string().contains("Blue Lantern"));
    assert_eq!(fs::read_dir(home.path()).unwrap().count(), 0);
}
