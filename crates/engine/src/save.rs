//! Persists session settings and reopen state in the engine's file format.
//!
//! Front ends provide the directory; [`blobs`] serializes and [`parse`] loads
//! the same files for windowed and headless clients.

#[cfg(not(target_arch = "wasm32"))]
mod writer;

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use mareader_settings::Settings;
use mareader_workspace::{PaneId, PaneTree};
use serde::{Deserialize, Serialize};

use crate::history::{PaneSlot, ReaderSession, RecentSessions, RouteHistory, RouteStop};
use crate::pane::ViewMode;
use crate::route::Route;
use crate::session::Waker;

/// Settings reach disk this long after a change, at most.
pub const EVERY: f64 = 0.5;
/// Schema version for multi-pane and route-history `session.json`.
pub const SESSION_VERSION: u32 = 2;

/// The user's choices, in `mareader_settings`' schema.
pub const SETTINGS_FILE: &str = "settings.json";
/// What was read at exit, so the next launch reopens it.
pub const SESSION_FILE: &str = "session.json";

/// The two files' text, each beside the name it is kept under.
pub type Blobs = [(&'static str, String); 2];

/// What reopens at launch: the file read at exit, on its page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LastDocument {
    pub path: PathBuf,
    pub page: usize,
    /// A book's block and offset, which outlast a change of type.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<(usize, usize)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spine: Option<mareader_library::SpinePosition>,
    #[serde(default)]
    pub pages: usize,
    /// The library book it was read as, so a twin reopens as itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub book: Option<mareader_library::BookId>,
}

/// Versioned v2 session state: active route, reader panes, history, recents.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedSession {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub route: Route,
    #[serde(default)]
    pub reader: ReaderSession,
    #[serde(default, skip_serializing_if = "RouteHistory::is_empty")]
    pub history: RouteHistory,
    #[serde(default, skip_serializing_if = "RecentSessions::is_empty")]
    pub recent_sessions: RecentSessions,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last: Option<LastDocument>,
}

const fn default_version() -> u32 {
    SESSION_VERSION
}

impl Default for SavedSession {
    fn default() -> Self {
        Self {
            version: SESSION_VERSION,
            route: Route::Reader,
            reader: ReaderSession::default(),
            history: RouteHistory::default(),
            recent_sessions: RecentSessions::default(),
            last: None,
        }
    }
}

impl SavedSession {
    /// Builds a 1-pane saved session from a single [`LastDocument`].
    pub fn from_last(last: LastDocument) -> Self {
        let reader = ReaderSession {
            tree: PaneTree::new(),
            active: PaneId(1),
            recent: vec![PaneId(1)],
            panes: vec![PaneSlot {
                pane: PaneId(1),
                doc: last.clone(),
                mode: ViewMode::default(),
            }],
            live_open: false,
        };
        let mut history = RouteHistory::default();
        history.sync_current(RouteStop::Reader(reader.clone()));
        let mut recent_sessions = RecentSessions::default();
        recent_sessions.record(reader.clone());
        Self {
            version: SESSION_VERSION,
            route: Route::Reader,
            reader,
            history,
            recent_sessions,
            last: Some(last),
        }
    }

    /// True when nothing meaningful is open or stored yet (`null` on disk).
    pub fn is_empty(&self) -> bool {
        self.route == Route::Reader
            && self.reader.is_empty()
            && self.history.len() <= 1
            && self.recent_sessions.is_empty()
            && self.last.is_none()
    }

    /// Cleans bounds, history caps, and optional file-presence checks.
    pub fn sanitize(&mut self, check_files: bool) {
        self.version = SESSION_VERSION;
        self.reader.live_open = false;
        let mut keep = |doc: &LastDocument| !check_files || doc.path.is_file();
        if self.reader.has_persisted_panes() {
            let _ = self.reader.retain_valid(&mut keep);
        }
        self.history.sanitize(&mut keep);
        self.recent_sessions.sanitize(&mut keep);
        if self.last.as_ref().is_some_and(|d| !keep(d)) {
            self.last = None;
        }
        if self.last.is_none() {
            self.last = self.reader.primary_document().cloned();
        }
    }
}

/// What a launch found: the choices, what to reopen, and any repair.
#[derive(Debug, Default)]
pub struct Loaded {
    pub settings: Settings,
    pub last: Option<LastDocument>,
    pub saved: Option<SavedSession>,
    /// What could not be read, for the log and a toast.
    pub notes: Vec<String>,
}

/// The engine's writing: where, when it last did, and whether it owes one.
pub struct Save {
    dir: Option<PathBuf>,
    wrote: f64,
    dirty: bool,
    failed: Option<String>,
    /// What was read, as the front end last reported it.
    last: Option<LastDocument>,
    saved: Option<SavedSession>,
    inline: bool,
    #[cfg(not(target_arch = "wasm32"))]
    waker: Option<Waker>,
    #[cfg(not(target_arch = "wasm32"))]
    writer: Option<writer::Writer>,
}

impl std::fmt::Debug for Save {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Save")
            .field("dir", &self.dir)
            .field("wrote", &self.wrote)
            .field("dirty", &self.dirty)
            .field("failed", &self.failed)
            .field("last", &self.last)
            .field("saved", &self.saved)
            .field("inline", &self.inline)
            .finish()
    }
}

impl Default for Save {
    fn default() -> Self {
        Self {
            dir: None,
            wrote: 0.0,
            dirty: false,
            failed: None,
            last: None,
            saved: None,
            inline: true,
            #[cfg(not(target_arch = "wasm32"))]
            waker: None,
            #[cfg(not(target_arch = "wasm32"))]
            writer: None,
        }
    }
}

impl Save {
    /// Writes into `dir`; none where a platform has no files, as a browser.
    pub fn new(dir: Option<PathBuf>) -> Self {
        Self {
            dir,
            wrote: f64::NEG_INFINITY,
            last: None,
            saved: None,
            ..Self::default()
        }
    }

    /// Runs writes inline on this thread when `on`, else on a worker thread.
    pub fn set_inline(&mut self, on: bool) {
        if on {
            self.drain(false);
        }
        self.inline = on;
    }

    /// Registers a wake callback notified when a background write fails.
    pub fn set_waker(&mut self, waker: Waker) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.waker = Some(waker);
        }
        #[cfg(target_arch = "wasm32")]
        let _ = waker;
    }

    /// Where the two files live, if they live anywhere.
    pub fn dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    /// What was read, as the front end last reported it.
    pub fn last(&self) -> Option<&LastDocument> {
        self.last.as_ref()
    }

    /// Full saved session snapshot, when present.
    pub fn saved(&self) -> Option<&SavedSession> {
        self.saved.as_ref()
    }

    /// Something persisted changed; the next due write carries it.
    pub fn touch(&mut self) {
        self.dirty = true;
    }

    /// Whether a write is owed.
    pub fn dirty(&self) -> bool {
        self.dirty
    }

    /// Remembers a single document; a difference owes a write.
    pub fn note(&mut self, last: Option<LastDocument>) {
        let saved = last.clone().map(SavedSession::from_last);
        if self.last == last && self.saved == saved {
            return;
        }
        self.last = last;
        self.saved = saved;
        self.touch();
    }

    /// Remembers the full session snapshot; a difference owes a write.
    pub fn note_session(&mut self, saved: Option<SavedSession>) {
        let normalized = saved.filter(|s| !s.is_empty());
        let last = normalized.as_ref().and_then(|s| {
            s.last
                .clone()
                .or_else(|| s.reader.primary_document().cloned())
        });
        if self.saved == normalized && self.last == last {
            return;
        }
        self.last = last;
        self.saved = normalized;
        self.touch();
    }

    /// Collects any background write error so callers can retry and report it.
    pub fn poll(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(why) = self.writer.as_mut().and_then(writer::Writer::take_failure) {
            self.failed = Some(why);
            self.dirty = true;
        }
    }

    /// Writes at most every [`EVERY`]; else the wait left, for a frame.
    pub fn write(&mut self, now: f64, settings: &Settings) -> Option<f64> {
        self.poll();
        if self.dir.is_none() || !self.dirty {
            return None;
        }
        let wait = self.wrote + EVERY - now;
        if wait > 0.0 {
            return Some(wait);
        }
        self.wrote = now;
        self.dirty = false;
        let dir = self.dir.clone()?;
        let encoded = match session_blobs(settings, self.saved.as_ref(), self.last.as_ref()) {
            Ok(encoded) => encoded,
            Err(why) => {
                self.failed = Some(why);
                self.dirty = true;
                return None;
            }
        };
        #[cfg(not(target_arch = "wasm32"))]
        if !self.inline {
            let writer = self.writer.get_or_insert_with(writer::Writer::spawn);
            writer.enqueue(dir, encoded, self.waker.as_ref());
            return None;
        }
        self.failed = write_blobs(&dir, &encoded).err();
        self.dirty = self.failed.is_some();
        None
    }

    /// Writes now: the app is exiting, or a test asks.
    pub fn flush(&mut self, settings: &Settings) {
        self.drain(true);
        self.wrote = f64::NEG_INFINITY;
        self.touch();
        let was_inline = self.inline;
        self.inline = true;
        self.write(0.0, settings);
        self.inline = was_inline;
    }

    /// Why a write was refused, once; a caller turns it into a toast.
    pub(crate) fn take_failure(&mut self) -> Option<String> {
        self.poll();
        self.failed.take()
    }

    fn drain(&mut self, drop_pending: bool) {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(writer) = &mut self.writer {
            writer.drain(drop_pending);
            self.poll();
        }
        #[cfg(target_arch = "wasm32")]
        let _ = drop_pending;
    }
}

/// Reads the two files; anything unreadable falls back, with a note.
pub fn load(dir: Option<&Path>) -> Loaded {
    let Some(dir) = dir else {
        return Loaded::default();
    };
    let mut notes = Vec::new();
    let choices = read(dir, SETTINGS_FILE, &mut notes);
    let session = read(dir, SESSION_FILE, &mut notes);
    let mut loaded = parse(choices, session);
    loaded.notes.extend(notes);
    loaded
}

/// Decodes `settings.json` and `session.json` (supporting `null`, v1, and v2).
pub fn parse(settings: Option<String>, session: Option<String>) -> Loaded {
    let mut notes = Vec::new();
    let choices = match settings {
        None => Settings::default(),
        Some(json) => {
            let loaded = mareader_settings::load(&json);
            notes.extend(loaded.notes);
            loaded.settings
        }
    };
    let (last, saved) = match session {
        None => (None, None),
        Some(json) => match parse_session(&json) {
            Ok(pair) => pair,
            Err(why) => {
                notes.push(format!("{SESSION_FILE} could not be read: {why}"));
                (None, None)
            }
        },
    };
    Loaded {
        settings: choices,
        last,
        saved,
        notes,
    }
}

fn parse_session(json: &str) -> Result<(Option<LastDocument>, Option<SavedSession>), String> {
    let value: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    if value.is_null() {
        return Ok((None, None));
    }
    if value.get("version").is_some() || value.get("reader").is_some() {
        let mut saved: SavedSession = serde_json::from_value(value).map_err(|e| e.to_string())?;
        saved.sanitize(false);
        let last = saved
            .last
            .clone()
            .or_else(|| saved.reader.primary_document().cloned());
        return Ok((last, (!saved.is_empty()).then_some(saved)));
    }
    let last: LastDocument = serde_json::from_value(value).map_err(|e| e.to_string())?;
    let saved = SavedSession::from_last(last.clone());
    Ok((Some(last), Some(saved)))
}

/// Encodes `settings.json` and `session.json` from a single [`LastDocument`].
pub fn blobs(settings: &Settings, last: Option<&LastDocument>) -> Result<Blobs, String> {
    let saved = last.cloned().map(SavedSession::from_last);
    session_blobs(settings, saved.as_ref(), last)
}

/// Encodes `settings.json` and v2 `session.json` (or `null` when empty).
pub fn session_blobs(
    settings: &Settings,
    saved: Option<&SavedSession>,
    last: Option<&LastDocument>,
) -> Result<Blobs, String> {
    let choices = mareader_settings::to_json(settings);
    let session = match saved.filter(|s| !s.is_empty()) {
        Some(state) => serde_json::to_string(state),
        None => match last {
            Some(doc) => serde_json::to_string(&SavedSession::from_last(doc.clone())),
            None => serde_json::to_string(&Option::<LastDocument>::None),
        },
    }
    .map_err(|e| format!("{SESSION_FILE}: {e}"))?;
    Ok([(SETTINGS_FILE, choices), (SESSION_FILE, session)])
}

/// Both files whole: a temp beside each, then a rename.
pub fn store(dir: &Path, settings: &Settings, last: Option<&LastDocument>) -> Result<(), String> {
    let encoded = blobs(settings, last)?;
    write_blobs(dir, &encoded)
}

fn write_blobs(dir: &Path, encoded: &Blobs) -> Result<(), String> {
    for (name, text) in encoded {
        write(dir, name, text.as_bytes())?;
    }
    Ok(())
}

fn write(dir: &Path, name: &str, bytes: &[u8]) -> Result<(), String> {
    mareader_library::disk::write_atomic(&dir.join(name), bytes).map_err(|e| format!("{name}: {e}"))
}

/// A file's text; none when there is no file yet, as at a first launch.
fn read(dir: &Path, name: &str, notes: &mut Vec<String>) -> Option<String> {
    match std::fs::read_to_string(dir.join(name)) {
        Ok(text) => Some(text),
        Err(why) if why.kind() == ErrorKind::NotFound => None,
        Err(why) => {
            notes.push(format!("{name} could not be read: {why}"));
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use mareader_library::{BookId, SpinePosition};
    use mareader_workspace::{Bounds, Side, SplitAxis};

    use super::*;
    use crate::host::Fake;
    use crate::session::Session;

    fn dir() -> Result<tempfile::TempDir, String> {
        tempfile::tempdir().map_err(|e| e.to_string())
    }

    fn put(path: &Path, text: &str) -> Result<(), String> {
        std::fs::write(path, text).map_err(|e| e.to_string())
    }

    fn choices() -> Settings {
        let mut settings = Settings::default();
        settings.text.font_size = 21.0;
        settings
    }

    fn last(path: &Path) -> LastDocument {
        LastDocument {
            path: path.to_path_buf(),
            page: 12,
            place: Some((3, 4)),
            spine: Some(SpinePosition {
                href: "chapter-2.xhtml".into(),
                item: 5,
                block: 3,
                offset: 4,
            }),
            pages: 30,
            book: Some(BookId(7)),
        }
    }

    fn owing(dir: &Path) -> Save {
        let mut save = Save::new(Some(dir.to_path_buf()));
        save.touch();
        save
    }

    #[test]
    fn settings_and_the_last_document_come_back_from_disk() -> Result<(), String> {
        let dir = dir()?;
        let file = dir.path().join("sample.epub");
        let mut save = owing(dir.path());
        save.note(Some(last(&file)));
        assert_eq!(save.write(0.0, &choices()), None);
        assert!(dir.path().join(SETTINGS_FILE).exists());
        assert!(dir.path().join(SESSION_FILE).exists());
        let loaded = load(Some(dir.path()));
        assert_eq!(loaded.settings, choices());
        assert_eq!(loaded.last.as_ref(), Some(&last(&file)));
        assert!(loaded.notes.is_empty(), "{:?}", loaded.notes);
        Ok(())
    }

    #[test]
    fn v1_and_v2_multipane_session_files_both_load_cleanly() -> Result<(), String> {
        let dir = dir()?;
        let a = dir.path().join("a.pdf");
        let b = dir.path().join("b.pdf");
        put(&a, "a")?;
        put(&b, "b")?;
        let v1 = serde_json::to_string(&last(&a)).map_err(|e| e.to_string())?;
        let from_v1 = parse(None, Some(v1));
        assert_eq!(from_v1.last.as_ref(), Some(&last(&a)));
        assert_eq!(
            from_v1.saved.as_ref().map(|s| s.reader.book_count()),
            Some(1)
        );

        let mut tree = PaneTree::new();
        let p2 = tree
            .split(
                PaneId(1),
                SplitAxis::Horizontal,
                Side::After,
                Bounds::new(0.0, 0.0, 1200.0, 800.0),
            )
            .map_err(|e| e.to_string())?;
        let reader = ReaderSession {
            tree: tree.clone(),
            active: p2,
            recent: vec![p2, PaneId(1)],
            panes: vec![
                PaneSlot {
                    pane: PaneId(1),
                    doc: last(&a),
                    mode: ViewMode::Single,
                },
                PaneSlot {
                    pane: p2,
                    doc: last(&b),
                    mode: ViewMode::Spread,
                },
            ],
            live_open: false,
        };
        let mut saved = SavedSession {
            version: SESSION_VERSION,
            route: Route::Library,
            reader,
            history: RouteHistory::default(),
            recent_sessions: RecentSessions::default(),
            last: Some(last(&b)),
        };
        saved.history.push(
            RouteStop::Reader(saved.reader.clone()),
            RouteStop::Library {
                at: None,
                scope: crate::library::Scope::All,
            },
        );
        saved.recent_sessions.record(saved.reader.clone());
        let encoded = session_blobs(&choices(), Some(&saved), saved.last.as_ref())?;
        let settings_text = encoded.first().map(|(_, t)| t.clone());
        let session_text = encoded.get(1).map(|(_, t)| t.clone());
        let round = parse(settings_text, session_text);
        let got = round.saved.ok_or("expected v2 saved session")?;
        assert_eq!(got.route, Route::Library);
        assert_eq!(got.reader.tree, tree);
        assert_eq!(got.reader.panes.len(), 2);
        assert!(got.history.can_go_back());
        assert_eq!(got.recent_sessions.items().len(), 1);
        Ok(())
    }

    #[test]
    fn the_two_files_travel_as_text_and_read_back() -> Result<(), String> {
        let dir = dir()?;
        let read = last(dir.path());
        let made = blobs(&choices(), Some(&read))?;
        let names: Vec<&str> = made.iter().map(|(name, _)| *name).collect();
        assert_eq!(names, vec![SETTINGS_FILE, SESSION_FILE]);
        let mut texts = made.into_iter();
        let Some((_, settings)) = texts.next() else {
            return Err("no settings".into());
        };
        let session = texts.next().map(|(_, text)| text);
        let loaded = parse(Some(settings), session);
        assert_eq!(loaded.settings.text.font_size, 21.0);
        assert_eq!(loaded.last, Some(read));
        assert!(loaded.notes.is_empty(), "{:?}", loaded.notes);
        Ok(())
    }

    #[test]
    fn a_flush_with_nothing_open_travels_as_null_and_says_nothing() -> Result<(), String> {
        let made = blobs(&choices(), None)?;
        let mut texts = made.into_iter();
        let Some((_, settings)) = texts.next() else {
            return Err("no settings".into());
        };
        let session = texts.next().map(|(_, text)| text);
        assert_eq!(session.as_deref(), Some("null"));
        let loaded = parse(Some(settings), session);
        assert_eq!(loaded.settings.text.font_size, 21.0);
        assert_eq!(loaded.last, None);
        assert!(loaded.notes.is_empty(), "{:?}", loaded.notes);
        let dir = dir()?;
        put(&dir.path().join(SESSION_FILE), "null")?;
        let on_disk = load(Some(dir.path()));
        assert_eq!(on_disk.last, None);
        assert!(on_disk.notes.is_empty(), "{:?}", on_disk.notes);
        Ok(())
    }

    #[test]
    fn a_temp_file_left_by_an_interrupted_write_is_not_read() -> Result<(), String> {
        let dir = dir()?;
        let mut save = owing(dir.path());
        save.write(0.0, &choices());
        let stale = dir.path().join(format!("{SETTINGS_FILE}.tmp"));
        put(&stale, "{\"text\": ")?;
        let loaded = load(Some(dir.path()));
        assert_eq!(loaded.settings, choices(), "the file beside it is read");
        assert!(loaded.notes.is_empty(), "{:?}", loaded.notes);
        save.flush(&Settings::default());
        put(&stale, "{\"text\": ")?;
        assert_eq!(load(Some(dir.path())).settings, Settings::default());
        Ok(())
    }

    #[test]
    fn choices_cut_in_half_load_as_defaults_and_say_so() -> Result<(), String> {
        let dir = dir()?;
        let cut = dir.path().join(SETTINGS_FILE);
        put(&cut, "{\"text\": {\"font_size\": 2")?;
        let loaded = load(Some(dir.path()));
        assert_eq!(loaded.settings, Settings::default());
        assert!(!loaded.notes.is_empty(), "a cut file is reported");
        Ok(())
    }

    #[test]
    fn one_section_gone_leaves_the_rest_of_the_choices() -> Result<(), String> {
        let dir = dir()?;
        let value = serde_json::to_value(choices());
        let mut root = value.map_err(|e| e.to_string())?;
        let Some(map) = root.as_object_mut() else {
            return Err("choices serialize to an object".into());
        };
        map.insert("paper".into(), serde_json::json!("not a section"));
        let json = serde_json::to_string(&root).map_err(|e| e.to_string())?;
        put(&dir.path().join(SETTINGS_FILE), &json)?;
        let loaded = load(Some(dir.path()));
        assert_eq!(loaded.settings.text.font_size, 21.0, "the rest survives");
        assert!(
            loaded.notes.iter().any(|n| n.contains("paper")),
            "{:?}",
            loaded.notes
        );
        Ok(())
    }

    #[test]
    fn a_session_file_that_will_not_parse_leaves_nothing_to_reopen() -> Result<(), String> {
        let dir = dir()?;
        put(&dir.path().join(SESSION_FILE), "{\"path\": ")?;
        let loaded = load(Some(dir.path()));
        assert_eq!(loaded.last, None);
        assert!(
            loaded.notes.iter().any(|n| n.contains(SESSION_FILE)),
            "{:?}",
            loaded.notes
        );
        Ok(())
    }

    #[test]
    fn without_a_directory_nothing_is_written_and_nothing_is_read() {
        let mut save = Save::default();
        save.touch();
        assert_eq!(save.write(0.0, &choices()), None);
        assert_eq!(save.dir(), None);
        let loaded = load(None);
        assert_eq!(loaded.settings, Settings::default());
        assert_eq!(loaded.last, None);
        assert!(loaded.notes.is_empty(), "{:?}", loaded.notes);
    }

    #[test]
    fn a_session_that_changed_nothing_writes_no_file() -> Result<(), String> {
        let dir = dir()?;
        let mut save = Save::new(Some(dir.path().to_path_buf()));
        assert_eq!(save.write(0.0, &choices()), None);
        assert!(!save.dirty());
        assert!(!dir.path().join(SETTINGS_FILE).exists(), "nothing was owed");
        Ok(())
    }

    #[test]
    fn a_write_waits_for_the_delay_and_a_flush_does_not() -> Result<(), String> {
        let dir = dir()?;
        let mut save = owing(dir.path());
        assert_eq!(save.write(0.0, &choices()), None, "due at once");
        save.touch();
        let wait = save.write(0.1, &choices());
        assert!(wait.is_some_and(|w| (w - 0.4).abs() < 1e-9), "{wait:?}");
        assert!(save.dirty(), "a skipped write is still owed");
        assert_eq!(save.write(0.6, &choices()), None, "the delay passed");
        save.touch();
        save.flush(&Settings::default());
        assert!(!save.dirty(), "a flush leaves nothing owed");
        assert_eq!(load(Some(dir.path())).settings, Settings::default());
        Ok(())
    }

    #[test]
    fn a_refused_write_is_still_owed() -> Result<(), String> {
        let dir = dir()?;
        let file = dir.path().join("a-file");
        put(&file, "not a directory")?;
        let mut save = owing(&file.join("state"));
        assert_eq!(save.write(0.0, &choices()), None);
        assert!(save.dirty(), "a refused write is owed again");
        let why = save.take_failure();
        assert!(
            why.as_ref().is_some_and(|w| w.contains(SETTINGS_FILE)),
            "{why:?}"
        );
        assert_eq!(save.take_failure(), None, "the reason is told once");
        Ok(())
    }

    #[test]
    fn a_document_remembered_twice_owes_one_write() -> Result<(), String> {
        let dir = dir()?;
        let file = dir.path().join("sample.pdf");
        let mut save = Save::new(Some(dir.path().to_path_buf()));
        save.note(Some(last(&file)));
        assert!(save.dirty(), "something to reopen is owed");
        save.note(Some(last(&file)));
        assert_eq!(save.write(0.0, &choices()), None);
        assert!(!save.dirty(), "the same document owes nothing more");
        save.note(Some(last(&file)));
        assert!(!save.dirty());
        save.note(None);
        assert!(save.dirty(), "a window left empty is worth a write");
        assert_eq!(save.write(0.5, &choices()), None);
        assert_eq!(load(Some(dir.path())).last, None);
        Ok(())
    }

    #[test]
    fn a_session_keeps_its_own_two_files() -> Result<(), String> {
        let dir = dir()?;
        let file = dir.path().join("sample.epub");
        let nowhere = Session::new(Arc::new(Fake::default()), Arc::new(|| {}));
        assert!(!nowhere.persists(), "no directory, nothing written");
        let host = Arc::new(Fake::under(dir.path()));
        let mut session = Session::from_loaded(
            host,
            Arc::new(|| {}),
            Loaded {
                settings: choices(),
                ..Default::default()
            },
        );
        session.set_inline(true);
        assert!(session.persists(), "the host named a directory");
        assert_eq!(session.keep(0.0, None), None, "nothing is owed yet");
        assert!(!dir.path().join(SETTINGS_FILE).exists());
        assert_eq!(session.keep(0.0, Some(last(&file))), None, "due at once");
        let loaded = load(Some(dir.path()));
        assert_eq!(loaded.settings, choices());
        assert_eq!(loaded.last.as_ref(), Some(&last(&file)));
        session.settle(None);
        assert_eq!(load(Some(dir.path())).last, None);
        assert!(session.drain().is_empty());
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn background_writes_persist_and_surface_failures() -> Result<(), String> {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let dir = dir()?;
        let mut save = Save::new(Some(dir.path().to_path_buf()));
        save.set_inline(false);
        let mut first = choices();
        first.paper.blend = true;
        save.touch();
        assert_eq!(save.write(0.0, &first), None);
        assert!(!save.dirty());
        save.set_inline(true);
        assert!(load(Some(dir.path())).settings.paper.blend);

        let blocker = dir.path().join("not-a-dir");
        std::fs::write(&blocker, b"x").map_err(|e| e.to_string())?;
        let woken = Arc::new(AtomicUsize::new(0));
        let woken_hit = Arc::clone(&woken);
        let mut bad = Save::new(Some(blocker));
        bad.set_waker(Arc::new(move || {
            woken_hit.fetch_add(1, Ordering::SeqCst);
        }));
        bad.set_inline(false);
        bad.touch();
        assert_eq!(bad.write(0.0, &first), None);
        bad.set_inline(true);
        assert!(woken.load(Ordering::SeqCst) >= 1);
        assert!(bad.dirty());
        assert!(bad.take_failure().is_some());
        Ok(())
    }
}
