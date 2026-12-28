//! Repo check (CLAUDE.md "Assets at runtime"; BACKLOG "Packaging"): no tracked file is an original
//! game asset. The game reads every asset at runtime from the player's own install, so the
//! repository ships none: no pack, model, texture, animation, movie, sound or script the original
//! ships. A file named with one of the original's extensions fails the check unless it is on
//! [`ALLOWED`], with its reason.
//!
//! The extensions are the ones the readers in `ntw_formats` decode (the original's file formats).
//! Generic ones (`.txt`, `.xml`, `.png`, `.bin`, `.db`) are left out: our own files use them.
//!
//! Checks the file names `git ls-files` lists (a tracked file deleted in the working tree is
//! skipped, as in `encoding.rs`). Skips cleanly when there is no `.git`.

use std::path::Path;
use std::process::Command;

/// Extensions of the original game's files, as the readers in `ntw_formats` decode them.
const ASSET_EXTENSIONS: &[&str] = &[
    "pack",
    "esf",
    "rigid_model",
    "rigid_model_header",
    "variant_weighted_mesh",
    "weighted_mesh",
    "mesh",
    "anim",
    "dds",
    "tga",
    "bik",
    "cml",
    "luac",
    "spt",
    "cuf",
    "twui",
    "loc",
    "texture",
];

/// Tracked files that may carry one of [`ASSET_EXTENSIONS`], with the reason. Empty: no tracked
/// file has one, and none should gain one (add a file here only with its reason).
const ALLOWED: [(&str, &str); 0] = [];

/// True if the file name's extension is one of the original game's.
fn is_asset(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.rsplit_once('.').is_some_and(|(_, ext)| ASSET_EXTENSIONS.iter().any(|e| e.eq_ignore_ascii_case(ext)))
}

/// The problems with one tracked path, one message each (none for a file that is fine).
fn scan(path: &str) -> Vec<String> {
    if !is_asset(path) || ALLOWED.iter().any(|(p, _)| *p == path) {
        return Vec::new();
    }
    vec![format!("{path}: looks like an original game asset; the game reads those from the player's install, so do not ship it")]
}

#[test]
fn is_asset_flags_the_original_extensions_only() {
    for path in ["data/x.pack", "rigidmodels/tower.RIGID_MODEL", "a/b/unit.dds", "campaigns/tut/startpos.esf", "x.variant_weighted_mesh"] {
        assert!(is_asset(path), "{path}");
    }
    for path in ["materials/wet_stone.toml", "maps/heightmap.png", "docs/notes.md", "Makefile", "pack.md", "crates/x/pack.rs", "pack"] {
        assert!(!is_asset(path), "{path}");
    }
    assert_eq!(scan("data/x.pack").len(), 1);
    assert!(scan("docs/notes.md").is_empty());
}

#[test]
fn no_original_game_asset_is_tracked() {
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
    let mut files = 0;
    let mut bad = Vec::new();
    for path in out.split(|&b| b == 0).filter(|p| !p.is_empty()) {
        let path = String::from_utf8_lossy(path);
        files += 1;
        bad.extend(scan(&path));
    }
    assert!(files > 100, "only {files} files listed; is the repository root right?");
    assert!(bad.is_empty(), "{} original game asset(s) tracked:\n{}", bad.len(), bad.join("\n"));
}
