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

fn preview(originals: Value) -> Value {
    let request = json!({"sourceRef":"Synthetic workshop","originals":originals});
    mother::capture::suggest(request.to_string().as_bytes()).unwrap()
}

#[test]
fn preview_links_only_an_unambiguous_earlier_choice_from_the_same_speaker() {
    let result = preview(json!([
        {"speaker":"user","author":"Alex","text":"Confirmed decision [Venue]: Use the hall."},
        {"speaker":"user","author":"Sam","text":"Confirmed decision [Venue]: Use the library."},
        {"speaker":"user","author":"Alex","text":"Decision correction [Venue]: Use the courtyard instead."},
        {"speaker":"user","author":"Jo","text":"Decision correction [Venue]: Use the park instead."}
    ]));
    let drafts = result["suggestions"].as_array().unwrap();
    assert_eq!(drafts.len(), 4);
    assert_eq!(drafts[2]["possibleCorrectionOf"], drafts[0]["evidence"]);
    assert_eq!(drafts[0]["possibleCorrection"], drafts[2]["evidence"]);
    assert!(drafts[1].get("possibleCorrection").is_none());
    assert!(drafts[3].get("possibleCorrectionOf").is_none());
    let ambiguous = preview(json!([
        {"speaker":"user","text":"Confirmed decision [Venue]: Use the hall."},
        {"speaker":"user","text":"Confirmed decision [Venue]: Use the library."},
        {"speaker":"user","text":"Decision correction [Venue]: Use the park instead."}
    ]));
    assert!(
        ambiguous["suggestions"][2]
            .get("possibleCorrectionOf")
            .is_none()
    );
}

#[test]
fn preview_does_not_promote_examples_or_fragments_of_a_qualified_claim() {
    for text in [
        "Example:\nI prefer afternoon meetings.",
        "She wrote:\nI decided to dye the curtains.",
        "I prefer outdoor seating. Only today.",
        "I prefer the early train. But only if the strike ends.",
        "If approved,\nI decided to move the workshop.",
        "I prefer black coffee. My API_key is a sample.",
    ] {
        assert_eq!(
            preview(json!([{"speaker":"user","text":text}]))["suggestions"],
            json!([]),
            "{text}"
        );
    }
    for text in [
        "I prefer tea.",
        "Prefiero café.",
        "I prefer appointments with Dr. Bell.",
    ] {
        let report = preview(json!([{"speaker":"user","text":text}]));
        assert_eq!(
            report["suggestions"][0]["selection"]["originals"][0]["text"],
            text
        );
    }
}

#[test]
fn wrapped_list_items_keep_identity_and_verbatim_evidence() {
    let text = "Notes 📝\r\n  • Please remember that Zoë works at Coral Lab.\n- Remember that my sister is Mai Lê.";
    let page = preview(json!([
        {"speaker":"user","author":"Nina","spokenAt":"2026-11-02T08:00:00Z","text":text},
        {"speaker":"assistant","text":"Please remember that Mai Lê lives in Paris."}
    ]));
    let drafts = page["suggestions"].as_array().unwrap();
    assert_eq!(drafts.len(), 2);
    assert_eq!(
        drafts[0]["person"],
        json!({"name":"Zoë","relationship":"works_at",
        "target":{"entityType":"mother:organization","displayName":"Coral Lab"}})
    );
    assert_eq!(
        drafts[1]["person"],
        json!({"name":"Mai Lê","relationship":"sister"})
    );
    for draft in drafts {
        let evidence = &draft["evidence"];
        let start = evidence["startByte"].as_u64().unwrap() as usize;
        let end = evidence["endByte"].as_u64().unwrap() as usize;
        let source = &draft["selection"]["originals"][0];
        assert_eq!(source["text"], &text[start..end]);
        assert_eq!(source["author"], "Nina");
        assert_eq!(source["spokenAt"], "2026-11-02T08:00:00Z");
        assert_eq!(draft["memorySpace"], "person");
    }
}

#[test]
fn withdrawal_only_withholds_the_previous_user_turn_by_that_author() {
    let page = preview(json!([
        {"speaker":"user","author":"Eli","text":"I prefer short calls."},
        {"speaker":"user","author":"Sam","text":"I decided to visit Rome."},
        {"speaker":"assistant","text":"Okay."},
        {"speaker":"user","author":"Sam","text":"Actually, scratch that."},
        {"speaker":"user","author":"Sam","text":"I decided to visit Rome."},
        {"speaker":"user","author":"Eli","text":"I changed my mind."},
        {"speaker":"assistant","text":"Scratch that."}
    ]));
    let drafts = page["suggestions"].as_array().unwrap();
    assert_eq!(drafts.len(), 2);
    assert_eq!(drafts[0]["evidence"]["passageIndex"], 0);
    assert_eq!(drafts[1]["evidence"]["passageIndex"], 4);
}

#[test]
fn corrections_survive_a_full_preview_with_original_offsets_and_authors() {
    let mut originals: Vec<_> = (0..12)
        .map(|i| json!({"speaker":"assistant","text":format!("Reflection: Workshop number {i}.")}))
        .collect();
    let text = "Café ☕.  Decision correction [Studio]: Move to the west wing.";
    for author in ["Alex", "Alex", "Bill"] {
        originals.push(json!({"speaker":"user","author":author,"text":text,
            "spokenAt":"2026-12-03T10:00:00Z"}));
    }
    let report = preview(json!(originals));
    let suggestions = report["suggestions"].as_array().unwrap();
    assert_eq!(suggestions.len(), 12);
    assert_eq!(report["omitted"], 2);
    for (draft, index) in suggestions[10..].iter().zip([12, 14]) {
        assert_eq!(draft["kind"], "decisionCorrection");
        let evidence = &draft["evidence"];
        assert_eq!(evidence["passageIndex"], index);
        let start = evidence["startByte"].as_u64().unwrap() as usize;
        let end = evidence["endByte"].as_u64().unwrap() as usize;
        let selection = &draft["selection"];
        let original = &selection["originals"][0];
        assert_eq!(original["text"], &text[start..end]);
        assert_eq!(original["spokenAt"], originals[index]["spokenAt"]);
        assert_eq!(original["author"], originals[index]["author"]);
        assert_eq!(selection["sourceRef"], "Synthetic workshop");
    }
    originals.push(json!({"speaker":"user","text":"Jangan simpan ini."}));
    let withheld = preview(json!(originals));
    assert_eq!(withheld["suggestions"], json!([]));
    assert!(withheld["excluded"] == true && !withheld.to_string().contains("Studio"));
}
