//! Platform capability seam for storage, cache, clipboard and external actions.
//!
//! Clients implement [`Host`]; [`Machine`] describes attached service paths.
//! The engine names no toolkit and starts no platform threads.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

/// What the engine asks of the machine it runs on, and nothing more.
///
/// A dialog is not here: what the reader has to look at is a `UiCommand` a
/// front end draws. Each of these is a thing only a machine can answer.
pub trait Host: Send + Sync {
    /// Where `settings.json` and `session.json` live; none writes neither.
    fn state_dir(&self) -> Option<PathBuf>;

    /// Where files that can be built again live; none asks for nothing.
    fn cache_dir(&self) -> Option<PathBuf>;

    /// Puts `text` on the machine's clipboard.
    fn set_clipboard(&self, text: String);

    /// Shows `path` in the file manager; false when it could not be shown.
    fn reveal(&self, path: &Path) -> bool;

    /// Hands `path` to the system's own player; false when nothing took it.
    fn open_external(&self, path: &Path) -> bool;
}

/// A host with no machine: it keeps what it was asked, and does nothing.
///
/// A test runs a session on one, so nothing it writes lands in the runner's
/// own folders, and what it asked the machine for can be read back.
#[derive(Default)]
pub struct Fake {
    state: Option<PathBuf>,
    cache: Option<PathBuf>,
    copied: Mutex<Vec<String>>,
    shown: Mutex<Vec<PathBuf>>,
    opened: Mutex<Vec<PathBuf>>,
}

impl Fake {
    /// A host with both its folders under `dir`, as a launch has them.
    pub fn under(dir: &Path) -> Self {
        Self {
            state: Some(dir.to_path_buf()),
            cache: Some(dir.join("cache")),
            ..Self::default()
        }
    }

    /// The text put on the clipboard, oldest first.
    pub fn copied(&self) -> Vec<String> {
        kept(&self.copied)
    }

    /// The paths shown in the file manager, oldest first.
    pub fn shown(&self) -> Vec<PathBuf> {
        kept(&self.shown)
    }

    /// The paths handed to the system's opener, oldest first.
    pub fn opened(&self) -> Vec<PathBuf> {
        kept(&self.opened)
    }
}

impl Host for Fake {
    fn state_dir(&self) -> Option<PathBuf> {
        self.state.clone()
    }

    fn cache_dir(&self) -> Option<PathBuf> {
        self.cache.clone()
    }

    fn set_clipboard(&self, text: String) {
        note(&self.copied, text);
    }

    fn reveal(&self, path: &Path) -> bool {
        note(&self.shown, path.to_path_buf());
        true
    }

    fn open_external(&self, path: &Path) -> bool {
        note(&self.opened, path.to_path_buf());
        true
    }
}

fn kept<T: Clone>(held: &Mutex<Vec<T>>) -> Vec<T> {
    held.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

fn note<T>(held: &Mutex<Vec<T>>, value: T) {
    held.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(value);
}

/// A host shared by a session and whatever else asks the machine.
pub type Shared = Arc<dyn Host>;

/// Optional directories and capabilities supplied by a host.
///
/// The engine does not discover paths: hosts choose them. Unset locations
/// leave their controllers in memory.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Machine {
    /// The library's rows.
    pub library: Option<PathBuf>,
    /// Covers and other files that can be built again.
    pub cache: Option<PathBuf>,
    /// Language packs.
    pub dictionaries: Option<PathBuf>,
    /// The word-level dataset.
    pub vocabulary: Option<PathBuf>,
    /// Downloaded voice models, with the pronunciation pack beside them.
    pub voices: Option<PathBuf>,
    /// The AI service's keys.
    pub ai: Option<PathBuf>,
    /// A helper a debug build may run in the service's place.
    pub ai_helper: Option<PathBuf>,
    /// The voices offered; the catalogue `speech` ships when none is named.
    pub offered: Option<&'static [mareader_speech::Model]>,
}

impl Machine {
    /// A machine with a library in `root` and nothing else: a test's, or a
    /// measurement's.
    pub fn library(root: PathBuf) -> Self {
        Self {
            library: Some(root),
            ..Self::default()
        }
    }

    /// A machine offering `offered` from `dir`, and no other service.
    pub fn voices(dir: PathBuf, offered: &'static [mareader_speech::Model]) -> Self {
        Self {
            voices: Some(dir),
            offered: Some(offered),
            ..Self::default()
        }
    }

    /// The places a launch has, under the two folders its host names.
    ///
    /// `state_dir` holds the engine's own two files and every service's
    /// folder; `cache_dir` is what the platform says may be thrown away.
    pub fn under(host: &dyn Host) -> Self {
        let cache = host.cache_dir();
        let Some(state) = host.state_dir() else {
            return Self {
                cache,
                ..Self::default()
            };
        };
        Self {
            library: Some(state.join("library")),
            cache,
            dictionaries: Some(state.join("dictionaries")),
            vocabulary: Some(state.join("vocabulary")),
            voices: Some(state.join("voice-models")),
            ai: Some(state.join("ai")),
            ai_helper: None,
            offered: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::session::Session;

    /// A directory that goes when the test does.
    fn dir() -> Result<tempfile::TempDir, String> {
        tempfile::tempdir().map_err(|e| e.to_string())
    }

    #[test]
    fn a_machine_takes_its_places_from_its_host() {
        let machine = Machine::under(&Fake::under(Path::new("/here")));

        assert_eq!(machine.library.as_deref(), Some(Path::new("/here/library")));
        assert_eq!(machine.cache.as_deref(), Some(Path::new("/here/cache")));
        assert_eq!(
            machine.dictionaries.as_deref(),
            Some(Path::new("/here/dictionaries"))
        );
        assert_eq!(
            machine.vocabulary.as_deref(),
            Some(Path::new("/here/vocabulary"))
        );
        assert_eq!(
            machine.voices.as_deref(),
            Some(Path::new("/here/voice-models"))
        );
        assert_eq!(machine.ai.as_deref(), Some(Path::new("/here/ai")));
        assert_eq!(machine.ai_helper, None, "a helper is a launch's own");
        assert_eq!(machine.offered, None, "so is a catalogue");
    }

    #[test]
    fn a_host_with_no_folders_names_no_places() {
        let machine = Machine::under(&Fake::default());

        assert_eq!(machine, Machine::default());
    }

    #[test]
    fn a_browser_host_names_a_cache_and_nothing_else() {
        let host = Fake {
            cache: Some(PathBuf::from("/cache")),
            ..Fake::default()
        };
        let machine = Machine::under(&host);

        assert_eq!(machine.cache.as_deref(), Some(Path::new("/cache")));
        assert_eq!(machine.library, None, "no folder, no library");
        assert_eq!(machine.ai, None);
    }

    #[test]
    fn a_fake_keeps_what_the_machine_was_asked_to_do() {
        let host = Arc::new(Fake::default());
        let machine: Shared = host.clone();

        machine.set_clipboard("the page's text".to_owned());
        assert!(machine.reveal(Path::new("/books/a.epub")));
        assert!(machine.open_external(Path::new("/cache/clip.mp4")));

        assert_eq!(host.copied(), ["the page's text".to_owned()]);
        assert_eq!(host.shown(), [PathBuf::from("/books/a.epub")]);
        assert_eq!(host.opened(), [PathBuf::from("/cache/clip.mp4")]);
    }

    #[test]
    fn a_session_keeps_its_files_where_its_host_says() -> Result<(), String> {
        let dir = dir()?;
        let host: Shared = Arc::new(Fake::under(dir.path()));
        let mut session = Session::new(host, Arc::new(|| {}));

        assert!(session.persists(), "the host named a folder");
        session.settle(None);
        assert!(dir.path().join(crate::save::SETTINGS_FILE).is_file());
        assert!(dir.path().join(crate::save::SESSION_FILE).is_file());
        Ok(())
    }

    #[test]
    fn a_session_wires_its_services_from_its_host() -> Result<(), String> {
        let dir = dir()?;
        let host: Shared = Arc::new(Fake::under(dir.path()));
        let session = Session::headless(host);

        assert!(session.persists());
        assert!(session.library().cache.is_some());
        assert!(!session.library().loading());
        #[cfg(not(target_arch = "wasm32"))]
        {
            assert!(session.dict().attached());
            assert!(session.vocab().attached());
            assert!(session.read_aloud().shelf.attached());
        }
        Ok(())
    }
}
