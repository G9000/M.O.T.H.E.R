use ra_ap_rustc_lexer::{FrontmatterAllowed, TokenKind, strip_shebang, tokenize};
use std::{fs, path::Path, process::Command};

#[test]
fn native_install_is_unavailable_without_touching_the_destination() {
    let root = tempfile::tempdir().unwrap();
    let parent = root.path().join("private-model-parent");
    let original = b"synthetic existing owner data";
    fs::write(&parent, original).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_mother"))
        .args(["model", "install"])
        .env("MOTHER_HOME", root.path())
        .env("MOTHER_MODEL_DIR", parent.join("model"))
        .current_dir(root.path())
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert_eq!(fs::read(&parent).unwrap(), original);
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
}

/// The attachment download and the tray's owner-confirmed update are the only HTTP clients.
const HTTP_CLIENTS: [&str; 2] = [
    "src/service/host_file.rs",
    "crates/windows-supervisor/src/tray/github.rs",
];

fn violations(source: &str, allow_http: bool) -> Vec<(usize, &'static str)> {
    let mut errors = Vec::new();
    let mut rest = &source[strip_shebang(source).unwrap_or(0)..];
    let mut line = 1;
    let mut block = None;
    for token in tokenize(rest, FrontmatterAllowed::Yes) {
        let (text, tail) = rest.split_at(token.len as usize);
        rest = tail;
        let start = line;
        line += text.bytes().filter(|&b| b == b'\n').count();
        let body = match token.kind {
            TokenKind::LineComment { doc_style: None } => &text[2..],
            TokenKind::BlockComment {
                doc_style: None, ..
            } => text[2..].trim_end_matches("*/"),
            TokenKind::Whitespace if line - start <= 1 => continue,
            _ => {
                if !allow_http
                    && matches!(token.kind, TokenKind::Ident | TokenKind::RawIdent)
                    && matches!(text, "ureq" | "r#ureq")
                {
                    errors.push((
                        start,
                        "Keep HTTP access in the files listed in HTTP_CLIENTS",
                    ));
                }
                block = None;
                continue;
            }
        };
        let (first, chars, reported) = block.get_or_insert((start, 0usize, false));
        *chars += body
            .lines()
            .map(|s| s.trim().chars().count())
            .sum::<usize>();
        if !*reported && (line - *first >= 3 || *chars > 200) {
            errors.push((*first, "Keep the reason in 3 lines and 200 characters. Move procedures to docs/ or behavior to a test."));
            *reported = true;
        }
    }
    errors
}

fn check_source(path: &Path, errors: &mut Vec<String>) {
    let kind = fs::symlink_metadata(path).unwrap().file_type();
    if kind.is_dir() {
        for entry in fs::read_dir(path).unwrap() {
            check_source(&entry.unwrap().path(), errors);
        }
    } else if kind.is_file() && path.extension().is_some_and(|ext| ext == "rs") {
        let source = fs::read_to_string(path).unwrap();
        let allow_http = path.starts_with("tests")
            || HTTP_CLIENTS.iter().any(|client| path == Path::new(client));
        for (line, reason) in violations(&source, allow_http) {
            errors.push(format!("{}:{line}: {reason}", path.display()));
        }
    }
}

#[test]
fn native_source_boundaries() {
    let mut errors = Vec::new();
    for root in [
        "build.rs",
        "src",
        "crates/windows-stdio/src",
        "crates/windows-supervisor/src",
        "crates/windows-supervisor/tests",
        "tests",
        "examples",
    ] {
        check_source(Path::new(root), &mut errors);
    }
    errors.sort();
    assert!(errors.is_empty(), "\n{}", errors.join("\n"));
}

#[test]
fn source_checks_distinguish_code_comments_and_literals() {
    let source = r###"//! Module docs
/// API notes
/// do not count
/// toward the limit.
let sample = br#"ureq
// a
// b
// c
// d"#;
/* one /* nested */ note */
// ureq
    "###;
    assert!(violations(source, false).is_empty());
    assert!(violations("use ureq::Agent;", true).is_empty());
    assert_eq!(violations("\nuse r#ureq as http;", false)[0].0, 2);
    assert_eq!(
        violations("\n// a\r\n// b\r\n/* c\n d */\n// e", false).len(),
        1
    );
    assert!(violations("// a\n// b\n\n// c\n// d", false).is_empty());
    assert!(violations(&format!("// {}", "語".repeat(200)), false).is_empty());
    assert_eq!(
        violations(&format!("// {}", "語".repeat(201)), false)[0].0,
        1
    );
}

#[test]
fn the_download_client_uses_only_explicit_features() {
    for manifest in [
        include_str!("../Cargo.toml"),
        include_str!("../crates/windows-supervisor/Cargo.toml"),
    ] {
        let runtime = manifest.split("[dev-dependencies]").next().unwrap();
        let declared: Vec<_> = runtime
            .lines()
            .filter(|line| line.trim_start().starts_with("ureq ="))
            .collect();
        assert_eq!(declared.len(), 1);
        assert!(declared[0].contains("default-features = false"));
    }
}
