//! `cargo xtask trapped` rejects toolkit-free files in the front end.
//!
//! Only `src/` is scanned; tests and examples are harnesses. Explicitly
//! allowlisted front-end files may remain outside the engine.

use std::path::{Path, PathBuf};

/// Files that may name no toolkit without leaving the front end.
///
/// Each is presentation with nowhere to go: the crate's root and its glyph
/// table.
pub const ALLOWED: &[&str] = &["lib.rs", "icons/pack.rs"];

/// Every word that means a toolkit crate is in play.
const TOOLKIT: &[&str] = &[
    "egui",
    "eframe",
    "egui_extras",
    "egui_kittest",
    "wgpu",
    "winit",
    "rfd",
];

/// True when `text` names a toolkit crate anywhere, comments included: a file
/// that explains egui is still a file about pixels.
pub fn names_toolkit(text: &str) -> bool {
    TOOLKIT.iter().any(|word| text.contains(word))
}

/// The `.rs` files under `root` that name no toolkit, by path from `root`.
pub fn free_files(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out.sort();
    out
}

fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(root, &path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            if !names_toolkit(&text)
                && let Ok(rel) = path.strip_prefix(root)
            {
                out.push(rel.to_string_lossy().into_owned());
            }
        }
    }
}

/// The files that are trapped, given what is found and what is allowed.
pub fn trapped(found: &[String], allowed: &[&str]) -> Vec<String> {
    found
        .iter()
        .filter(|rel| !allowed.iter().any(|a| a == rel))
        .cloned()
        .collect()
}

fn source_dir() -> PathBuf {
    crate::root().join("crates/ui-egui/src")
}

pub fn run(_: &[String]) -> Result<(), String> {
    let root = crate::root();
    let found = free_files(&source_dir());
    let left = trapped(&found, ALLOWED);
    let multi = multi_binary_test_crates(&root);
    let suffixed = suffixed_test_files(&root);
    println!(
        "trapped: {} toolkit-free file(s); {} multi-binary test crate(s); {} *_tests.rs file(s)",
        left.len(),
        multi.len(),
        suffixed.len()
    );
    if !multi.is_empty() {
        return Err(format!(
            "crates with >= 2 files in tests/ must set `autotests = false`:\n  {}",
            multi.join("\n  ")
        ));
    }
    if !suffixed.is_empty() {
        return Err(format!(
            "use `<mod>/tests.rs` instead of `*_tests.rs`:\n  {}",
            suffixed.join("\n  ")
        ));
    }
    if left.is_empty() {
        return Ok(());
    }
    Err(format!(
        "{} file(s) name no toolkit and belong below the front end:\n  {}",
        left.len(),
        left.join("\n  ")
    ))
}

fn count_rs(dir: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .map(|e| e.path())
        .map(|p| {
            if p.is_dir() {
                count_rs(&p)
            } else {
                usize::from(p.extension().is_some_and(|e| e == "rs"))
            }
        })
        .sum()
}

fn multi_binary_test_crates(root: &Path) -> Vec<String> {
    let mut bad = Vec::new();
    for group in ["crates", "apps"] {
        let Ok(entries) = std::fs::read_dir(root.join(group)) else {
            continue;
        };
        for entry in entries.flatten() {
            let pkg = entry.path();
            let cargo = pkg.join("Cargo.toml");
            if count_rs(&pkg.join("tests")) >= 2
                && let Ok(text) = std::fs::read_to_string(&cargo)
                && !text.contains("autotests = false")
                && let Ok(rel) = cargo.strip_prefix(root)
            {
                bad.push(rel.to_string_lossy().into_owned());
            }
        }
    }
    bad.sort();
    bad
}

fn suffixed_test_files(root: &Path) -> Vec<String> {
    let mut bad = Vec::new();
    for dir in ["crates", "apps", "xtask"] {
        collect_suffixed(root, &root.join(dir), &mut bad);
    }
    bad.sort();
    bad
}

fn collect_suffixed(root: &Path, dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_suffixed(root, &path, out);
        } else if path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.ends_with("_tests.rs"))
            && let Ok(rel) = path.strip_prefix(root)
        {
            out.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(paths: &[&str]) -> Vec<String> {
        paths.iter().map(|p| (*p).to_string()).collect()
    }

    #[test]
    fn a_file_that_explains_egui_is_still_about_pixels() {
        assert!(names_toolkit("//! A view over egui's Ui."));
        assert!(names_toolkit("use egui::Context;"));
        assert!(names_toolkit("let frame = eframe::Frame;"));
        assert!(!names_toolkit("//! Windows and doors."));
        assert!(!names_toolkit("use mareader_session::Session;"));
    }

    #[test]
    fn the_allowlisted_files_are_not_trapped() {
        let found = files(&["lib.rs", "icons/pack.rs", "export.rs", "library/picks.rs"]);
        let left = trapped(&found, ALLOWED);
        assert_eq!(left, files(&["export.rs", "library/picks.rs"]));
    }

    #[test]
    fn nothing_is_trapped_when_the_crate_is_all_views() {
        assert!(trapped(&files(&["lib.rs"]), ALLOWED).is_empty());
        assert!(trapped(&[], ALLOWED).is_empty());
    }

    /// The allowlist is the whole of what may stay, so it cannot grow quietly.
    #[test]
    fn two_files_may_name_no_toolkit() {
        assert_eq!(ALLOWED, &["lib.rs", "icons/pack.rs"]);
        // One more toolkit-free file, and the gate fails on it by name.
        let left = trapped(&files(&["app/options.rs"]), ALLOWED);
        assert_eq!(left, files(&["app/options.rs"]));
    }

    #[test]
    fn workspace_keeps_canonical_test_layout() {
        let root = crate::root();
        assert!(multi_binary_test_crates(&root).is_empty());
        assert!(suffixed_test_files(&root).is_empty());
    }
}
