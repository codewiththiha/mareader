//! One owner for every exit: the engine, never a surface's own clock.
//!
//! A floating surface that keeps its own leave record is how a close came to
//! vanish between two frames (the chooser's cards, then the dropdown's search
//! field). The record now lives in `shared::engine` — and the popup ghost,
//! which replays a menu's last paint — so this scan fails if a surface starts
//! keeping one again.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

/// The only files allowed to hold a leave: the engine, and the popup ghost.
const OWNERS: &[&str] = &["shared/engine.rs", "shared/popup.rs"];

/// Words that mean a surface kept its own exit.
const BESPOKE: &[&str] = &[
    "Reverse::new().source_time",
    ".source_time(",
    "choreo::satellite_exit",
    "Outro::Auto(",
    "Outro::Only(",
    "\"field-leaving\"",
    "\"field-opened\"",
    "\"study-choose-leave\"",
    "leave_key",
    "leaving_at",
    "out_span",
];

#[test]
fn every_exit_is_the_engines() {
    let auto_outro = mareader_choreo::AUTO_OUTRO;
    assert!(auto_outro, "an entrance must imply its exit");
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut checked = 0;
    for file in sources(&root) {
        let rel = file
            .strip_prefix(&root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        if OWNERS.contains(&rel.as_str()) {
            continue;
        }
        let text = std::fs::read_to_string(&file).unwrap();
        checked += 1;
        for word in BESPOKE {
            assert!(
                !text.contains(word),
                "{rel} keeps its own exit ({word}): ask shared::engine instead"
            );
        }
    }
    assert!(checked > 100, "the scan found only {checked} files");
}

/// Every Rust source under `dir`, walked.
fn sources(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            out.extend(sources(&path));
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
    out
}
