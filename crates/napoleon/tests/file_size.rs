//! Repo check: no non-test Rust source file under `crates/` passes [`LIMIT`] lines, so no file grows
//! like `ui/campaign.rs` (7,985 lines) again. Lines of an inline `#[cfg(test)] mod` do not count; a
//! file under a `tests/` directory, or named `tests.rs`, is test code and is not checked.
//!
//! A file already over the limit is on [`ALLOW`] with its present size as the ceiling: it fails if it
//! grows past that, and its entry fails once the file is back under the limit, so the list only shrinks.
//!
//! Skips cleanly when there is no `.git`, as `encoding.rs` does.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

/// The most lines a non-test source file may have.
const LIMIT: usize = 3000;

/// Files over [`LIMIT`] that are allowed for now, with the size they have today (the ceiling).
const ALLOW: [(&str, usize); 1] = [("crates/ntw_script/src/ui/host.rs", 3040)];

/// The lines of `text` that are code: an inline `#[cfg(test)] mod` and its attribute are not counted.
fn code_lines(text: &str) -> usize {
    let mut count = 0;
    // A `#[cfg(test)]` line not yet counted: it counts only if no inline module follows it.
    let mut held = false;
    // Brace depth inside an inline test module (0 outside it).
    let mut depth: i64 = 0;
    for line in text.lines() {
        if depth > 0 {
            depth += brace_delta(line);
            continue;
        }
        let t = line.trim();
        if held {
            held = false;
            if opens_module(t) {
                depth = brace_delta(line);
                continue;
            }
            count += 1;
        }
        if t == "#[cfg(test)]" {
            held = true;
            continue;
        }
        count += 1;
    }
    if held {
        count += 1;
    }
    count
}

fn brace_delta(line: &str) -> i64 {
    line.matches('{').count() as i64 - line.matches('}').count() as i64
}

fn opens_module(t: &str) -> bool {
    let t = t.strip_prefix("pub(crate) ").or_else(|| t.strip_prefix("pub ")).unwrap_or(t);
    t.starts_with("mod ") && t.contains('{')
}

fn is_test_file(path: &str) -> bool {
    path.split('/').any(|s| s == "tests") || path.ends_with("/tests.rs")
}

#[test]
fn inline_test_modules_do_not_count() {
    let src = "fn a() {}\n#[cfg(test)]\nmod tests {\n    fn b() {\n        let _ = 1;\n    }\n}\nfn c() {}\n";
    assert_eq!(code_lines(src), 2, "the test module and its attribute are not code");
    let attr_on_fn = "#[cfg(test)]\nfn only_in_tests() {}\nfn c() {}\n";
    assert_eq!(code_lines(attr_on_fn), 3, "an attribute on a plain item is code");
    assert!(is_test_file("crates/x/tests/y.rs") && is_test_file("crates/x/src/tests.rs"));
    assert!(!is_test_file("crates/x/src/tests_helper.rs"));
}

#[test]
fn no_source_file_passes_the_limit() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = match Command::new("git").arg("-C").arg(&root).args(["ls-files", "-z"]).output() {
        Ok(o) if o.status.success() => o.stdout,
        Ok(o) => {
            eprintln!("skipped: not a git checkout ({})", String::from_utf8_lossy(&o.stderr).trim());
            return;
        }
        Err(e) => {
            eprintln!("skipped: git is not available ({e})");
            return;
        }
    };
    let mut over = Vec::new();
    let mut measured: BTreeMap<String, usize> = BTreeMap::new();
    let mut files = 0;
    for path in out.split(|&b| b == 0).filter(|p| !p.is_empty()) {
        let path = String::from_utf8_lossy(path);
        if !path.starts_with("crates/") || !path.ends_with(".rs") || is_test_file(&path) {
            continue;
        }
        // A tracked file deleted in the working tree is not this check's business.
        let Ok(bytes) = std::fs::read(root.join(path.as_ref())) else { continue };
        files += 1;
        let lines = code_lines(&String::from_utf8_lossy(&bytes));
        match ALLOW.iter().find(|(p, _)| *p == path) {
            Some((_, ceiling)) => {
                measured.insert(path.to_string(), lines);
                if lines > *ceiling {
                    over.push(format!("{path}: {lines} lines, past its allow-list ceiling of {ceiling}"));
                }
            }
            None if lines > LIMIT => over.push(format!("{path}: {lines} lines, over the {LIMIT}-line limit")),
            None => {}
        }
    }
    for (p, _) in ALLOW {
        if measured.get(p).is_none_or(|&n| n <= LIMIT) {
            over.push(format!("{p}: on the allow-list but no longer over {LIMIT} lines; remove its entry"));
        }
    }
    assert!(files > 100, "only {files} files checked; is the repository root right?");
    assert!(over.is_empty(), "{} file-size problems (split the file, or allow-list it with its size):\n{}", over.len(), over.join("\n"));
}
