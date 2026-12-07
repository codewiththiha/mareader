//! Imports legacy eframe storage once into engine-owned persistence.
//!
//! Native launches migrate its two keys to files; browsers persist
//! `Session::blobs` in page storage and never write legacy storage.

use std::path::{Path, PathBuf};

use eframe::Storage;
use mareader_engine::save::{self, Loaded};
use mareader_settings::Settings;

/// The key an older build's choices were written under.
pub const SETTINGS_KEY: &str = "settings";
/// Kept apart from settings: it says what was read, not how to read.
pub const LAST_DOCUMENT_KEY: &str = "last_document";

/// The store a browser keeps, named here so nothing else has to name it.
pub type Store<'a> = dyn Storage + 'a;

/// What a launch starts with: the engine's two files, or an older store.
pub fn once(storage: Option<&Store<'_>>, dir: Option<PathBuf>) -> Loaded {
    match dir {
        None => kept_or(storage),
        Some(dir) => files(storage, &dir),
    }
}

/// Whether the engine's two are kept beside a store, as a browser keeps them.
pub fn keeps() -> bool {
    cfg!(target_arch = "wasm32")
}

/// The store an older build left, read as it stands: the launch that imports.
pub fn browser(storage: Option<&Store<'_>>) -> Loaded {
    let mut notes = Vec::new();
    let settings = match storage.and_then(|s| s.get_string(SETTINGS_KEY)) {
        None => Settings::default(),
        Some(json) => {
            let loaded = mareader_settings::load(&json);
            notes.extend(loaded.notes);
            loaded.settings
        }
    };
    let held = storage.and_then(|s| s.get_string(LAST_DOCUMENT_KEY));
    let last = match held {
        None => None,
        Some(json) => match serde_json::from_str(&json) {
            Ok(last) => last,
            Err(why) => {
                notes.push(format!("{LAST_DOCUMENT_KEY} could not be read: {why}"));
                None
            }
        },
    };
    Loaded {
        settings,
        last,
        saved: None,
        notes,
    }
}

/// The engine's files, with an older build's keys moved in when they are new.
fn files(storage: Option<&Store<'_>>, dir: &Path) -> Loaded {
    let fresh = !dir.join(save::SETTINGS_FILE).exists() && !dir.join(save::SESSION_FILE).exists();
    let held = storage.is_some_and(|s| {
        s.get_string(SETTINGS_KEY).is_some() || s.get_string(LAST_DOCUMENT_KEY).is_some()
    });
    if !fresh || !held {
        return save::load(Some(dir));
    }
    let moved = browser(storage);
    match save::store(dir, &moved.settings, moved.last.as_ref()) {
        Ok(()) => {
            let mut loaded = save::load(Some(dir));
            // A repair made on the way in is said once, at that launch.
            loaded.notes.extend(moved.notes);
            loaded
        }
        Err(why) => {
            let mut kept = moved;
            let note = format!("the stored settings did not move: {why}");
            kept.notes.push(note);
            kept
        }
    }
}

/// The page's own store, where a platform with no files keeps the two.
#[cfg(target_arch = "wasm32")]
fn page_store() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

/// The key one of the engine's two files is kept under.
#[cfg(target_arch = "wasm32")]
fn key(name: &str) -> String {
    format!("mareader/{name}")
}

/// One of the two files' text, as the page keeps it.
#[cfg(target_arch = "wasm32")]
fn read_kept(name: &str) -> Option<String> {
    page_store()?.get_item(&key(name)).ok()?
}

/// The two files as a page keeps them; none at the launch that imports.
#[cfg(target_arch = "wasm32")]
fn held() -> Option<Loaded> {
    let settings = read_kept(save::SETTINGS_FILE);
    let session = read_kept(save::SESSION_FILE);
    if settings.is_none() && session.is_none() {
        return None;
    }
    Some(save::parse(settings, session))
}

/// A page reads the two the engine keeps there, and only a launch that has
/// neither falls back to the store an older build left.
#[cfg(target_arch = "wasm32")]
fn kept_or(storage: Option<&Store<'_>>) -> Loaded {
    held().unwrap_or_else(|| browser(storage))
}

/// Anywhere with files, a launch with no directory has nowhere to read.
#[cfg(not(target_arch = "wasm32"))]
fn kept_or(storage: Option<&Store<'_>>) -> Loaded {
    browser(storage)
}

/// The engine's two files, kept where a platform with no files can keep them.
#[cfg(target_arch = "wasm32")]
pub fn keep(app: &crate::MareaderApp) {
    let Ok(blobs) = app.session().blobs() else {
        return;
    };
    let Some(store) = page_store() else {
        return;
    };
    for (name, text) in blobs {
        // A temp key first, so a write stopped halfway leaves the file before.
        let tmp = format!("{}.tmp", key(name));
        if store.set_item(&tmp, &text).is_err() {
            continue;
        }
        if store.set_item(&key(name), &text).is_err() {
            continue;
        }
        // A temp key the store kept would harm nothing, so a refusal stands.
        let _ = store.remove_item(&tmp);
    }
}

/// Anywhere with a state directory, the engine's two files are the whole of
/// what persists, and eframe's store is left alone after its one read.
#[cfg(not(target_arch = "wasm32"))]
pub fn keep(_app: &crate::MareaderApp) {}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use mareader_engine::host::{Fake, Machine, Shared};
    use mareader_engine::save::LastDocument;

    use super::*;
    use crate::MareaderApp;

    /// The app a launch builds on a host with no machine, as a browser's.
    fn built(loaded: Loaded) -> MareaderApp {
        let host: Shared = Arc::new(Fake::default());
        MareaderApp::from_loaded(loaded, &egui::Context::default(), host, Machine::default())
    }

    /// The store a browser keeps, as a map of two keys.
    #[derive(Default)]
    struct Memory(std::collections::HashMap<String, String>);

    impl Memory {
        fn with(key: &str, value: &str) -> Self {
            let mut disk = Self::default();
            disk.put(key, value);
            disk
        }

        fn put(&mut self, key: &str, value: &str) {
            self.0.insert(key.to_owned(), value.to_owned());
        }
    }

    impl eframe::Storage for Memory {
        fn get_string(&self, key: &str) -> Option<String> {
            self.0.get(key).cloned()
        }

        fn set_string(&mut self, key: &str, value: String) {
            self.0.insert(key.to_owned(), value);
        }

        fn remove_string(&mut self, key: &str) {
            self.0.remove(key);
        }

        fn flush(&mut self) {}
    }

    /// A directory that goes when the test does.
    fn dir() -> Result<tempfile::TempDir, String> {
        tempfile::tempdir().map_err(|e| e.to_string())
    }

    fn written(value: &serde_json::Value) -> Result<String, String> {
        serde_json::to_string(value).map_err(|e| e.to_string())
    }

    #[test]
    fn repaired_settings_surface_an_error_toast() {
        let bad = r#"{"version":1,"motion":{"zoom":"often"}}"#;
        let app = built(once(Some(&Memory::with(SETTINGS_KEY, bad)), None));
        assert_eq!(
            app.toast().map(|t| t.tone),
            Some(mareader_engine::toast::Tone::Error)
        );
    }

    /// A launch with no directory and no page store reads an older build's
    /// store as it stands on each launch, keeping its keys intact.
    #[test]
    fn a_launch_with_nowhere_to_read_keeps_reading_the_store() {
        let mut settings = Settings::default();
        settings.text.font_size = 21.0;
        let json = mareader_settings::to_json(&settings);
        let disk = Memory::with(SETTINGS_KEY, &json);
        for launch in 0..2 {
            let loaded = once(Some(&disk), None);
            assert_eq!(loaded.settings.text.font_size, 21.0, "launch {launch}");
            assert!(loaded.notes.is_empty(), "{:?}", loaded.notes);
        }
        assert_eq!(
            disk.get_string(SETTINGS_KEY).as_deref(),
            Some(json.as_str())
        );
    }

    #[test]
    fn the_two_keys_move_into_the_engine_files_once() -> Result<(), String> {
        let dir = dir()?;
        let mut settings = Settings::default();
        settings.text.font_size = 21.0;
        let path = PathBuf::from("/a-sample.pdf");
        let last = LastDocument {
            path,
            page: 12,
            place: Some((3, 4)),
            spine: None,
            pages: 30,
            book: None,
        };
        let json = written(&serde_json::json!(last))?;
        let mut disk = Memory::with(SETTINGS_KEY, &mareader_settings::to_json(&settings));
        disk.put(LAST_DOCUMENT_KEY, &json);
        let moved = once(Some(&disk), Some(dir.path().to_path_buf()));
        assert_eq!(moved.settings.text.font_size, 21.0);
        assert_eq!(moved.last.as_ref(), Some(&last));
        assert!(dir.path().join(save::SETTINGS_FILE).exists(), "written");
        assert!(dir.path().join(save::SESSION_FILE).exists(), "written");
        // The store is not read again: an empty one finds what the files hold.
        let empty = Memory::default();
        let again = once(Some(&empty), Some(dir.path().to_path_buf()));
        assert_eq!(again.settings.text.font_size, 21.0);
        assert_eq!(again.last.as_ref(), Some(&last));
        assert!(again.notes.is_empty(), "{:?}", again.notes);
        Ok(())
    }

    #[test]
    fn a_store_that_will_not_move_leaves_what_it_held() -> Result<(), String> {
        let dir = dir()?;
        let blocked = dir.path().join("a-file");
        std::fs::write(&blocked, "not a directory").map_err(|e| e.to_string())?;
        let mut settings = Settings::default();
        settings.text.font_size = 21.0;
        let disk = Memory::with(SETTINGS_KEY, &mareader_settings::to_json(&settings));
        let into = blocked.join("state");
        let loaded = once(Some(&disk), Some(into));
        assert_eq!(loaded.settings.text.font_size, 21.0, "the store is kept");
        assert!(
            loaded.notes.iter().any(|n| n.contains("did not move")),
            "{:?}",
            loaded.notes
        );
        Ok(())
    }
}
