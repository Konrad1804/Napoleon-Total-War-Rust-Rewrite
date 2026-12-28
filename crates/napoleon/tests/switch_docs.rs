//! Repo check (docs/BUILDING_AND_RUNNING.md, README.md): every command-line switch the documents
//! name is one the program reads. A documented `--switch` that appears nowhere as a string literal
//! in `crates/napoleon/src` fails the check, so a renamed or removed switch cannot linger in the docs.
//!
//! Which words count as switches: on a `cargo run` line only the words after its ` -- ` (the
//! program's own arguments) count. Other cargo lines (`cargo test`, `cargo clippy`, `cargo build`)
//! are cargo's own or the test harness's, so they count nothing. Every other line counts all of its
//! `--words`.

use std::fs;
use std::path::Path;

/// The documents whose switches are checked, relative to the repository root.
const DOCS: [&str; 2] = ["docs/BUILDING_AND_RUNNING.md", "README.md"];

/// The `--switch` words in one line of a document that the program itself reads.
fn switches_in(line: &str) -> Vec<&str> {
    let text = if line.contains("cargo run") {
        match line.split_once(" -- ") {
            Some((_, after)) => after,
            None => return Vec::new(),
        }
    } else if line.contains("cargo") {
        return Vec::new();
    } else {
        line
    };
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(rel) = text[from..].find("--") {
        let at = from + rel;
        let name = &text[at + 2..];
        let name_len = name.bytes().take_while(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-').count();
        let starts_word = name.starts_with(|c: char| c.is_ascii_lowercase());
        let follows_word = text[..at].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '-');
        if starts_word && !follows_word {
            found.push(&text[at..at + 2 + name_len]);
        }
        from = at + 2;
    }
    found
}

/// All Rust source under `dir`, concatenated.
fn source_text(dir: &Path) -> String {
    let mut out = String::new();
    for entry in fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())) {
        let path = entry.expect("directory entry").path();
        if path.is_dir() {
            out.push_str(&source_text(&path));
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push_str(&fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())));
        }
    }
    out
}

#[test]
fn switches_are_read_from_program_lines_only() {
    assert_eq!(switches_in("cargo run -p napoleon --release    # full speed"), Vec::<&str>::new());
    assert_eq!(switches_in("cargo test --workspace -- --ignored"), Vec::<&str>::new());
    assert_eq!(switches_in("cargo run -p napoleon -- --campaign eur_napoleon --campaign-faction france"), ["--campaign", "--campaign-faction"]);
    assert_eq!(switches_in("| `--campaign-ai on\\|off` | The campaign AI plays the other factions. |"), ["--campaign-ai"]);
    assert_eq!(switches_in("Use `--ui-scale <n>` or `--no-intro`."), ["--ui-scale", "--no-intro"]);
    assert_eq!(switches_in("Pass options after `--`, for example."), Vec::<&str>::new());
    assert_eq!(switches_in("a word-with--dashes is not a switch"), Vec::<&str>::new());
}

#[test]
fn every_documented_switch_is_read_by_the_program() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let src = source_text(&root.join("crates/napoleon/src"));
    let mut problems = Vec::new();
    for doc in DOCS {
        let text = fs::read_to_string(root.join(doc)).unwrap_or_else(|e| panic!("{doc}: {e}"));
        for line in text.lines() {
            for switch in switches_in(line) {
                if !src.contains(&format!("\"{switch}\"")) {
                    problems.push(format!("{doc}: `{switch}` is documented, but no string literal in crates/napoleon/src reads it: {}", line.trim()));
                }
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
