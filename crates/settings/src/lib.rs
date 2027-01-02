//! Every user setting as typed data, with ranges and loading (L2).
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable,
    clippy::indexing_slicing
)]

mod ai;
mod ai_backups;
mod ai_job;
mod ai_task;
mod language;
mod load;
mod opds;
mod reader;
mod selection_migration;
mod skills;
mod space;
mod study;
mod study_mode;
mod swatch;
mod text;
mod updates;
mod words;
mod workspace;

use mareader_appearance::{Appearance, Preset, builtin_presets, preset_id};
use mareader_library::View;
use serde::{Deserialize, Serialize};

pub use ai::{
    AiSettings, AiTasks, Endpoint, ExplainTask, ModelPreset, OrganizeTask, PageRun, PageStart,
    PageTask, PresetId, Provider, SimplifyTask, SummarizeTask, SummaryStyle, TranslateTask,
    language_name,
};
pub use ai_backups::Backups;
pub use ai_job::Job;
pub use ai_task::{Class, Retry, Routes, TaskId, TaskSpec, no_model};
pub use language::{effective_language, language_tag};
pub use load::{Loaded, load, to_json};
pub use opds::{Catalog, DESCRIPTION_MAX, OpdsSettings, POPULAR, PopularCatalog, popular, url_key};
pub use reader::{
    AppearanceMenuStyle, Bar, ChromeSettings, FloatingLabelStyle, Highlight, KeyCombo,
    LayoutSettings, MotionSettings, PageIndicatorStyle, PaperArea, PaperMode, PaperSettings, Pass,
    Player, ReadAloudSettings, ScrollbarSettings, ShortcutAdd, ShortcutRow, Skip, Skips,
    StartupFit,
};
pub use skills::{CustomSkill, Skill, SkillId, Skills};
pub use space::SpaceSettings;
pub use study::StudySettings;
pub use study::{
    Accent, BarItem, CefrLevel, CefrSettings, DictionaryOpens, DictionarySettings,
    DictionaryWindow, GlossDensity, GlossSettings, HighlightSettings, Notation, Pen, PickColor,
    PronunciationSettings, Reserved, WINDOW_MIN,
};
pub use study_mode::{StudyModeSettings, StudyTask};
pub use swatch::Swatch;
pub use text::{BookDesign, ColumnAlign, FontChoice, FontFamily, SystemFont, TextSettings};
pub use updates::UpdateSettings;
pub use words::{
    WORD_LANGUAGES, WORD_PRESETS, WordFields, WordGroup, WordLayout, WordList, WordListSettings,
    WordOutput, WordPreset, WordSort,
};
pub use workspace::{
    Corners, DEFAULT_PINNED_SESSIONS, EdgeParking, HistoryReach, LibraryClick, MAX_PINNED_SESSIONS,
    PaneFocus, PaneLook, WorkspaceSettings,
};

/// Bumped with every migration step in `load.rs`.
pub const SCHEMA_VERSION: u32 = 11;

/// The whole persisted state of the user's choices.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub version: u32,
    pub appearance: Appearance,
    /// The user's own presets; the built-ins live in code.
    pub user_presets: Vec<Preset>,
    pub chrome: ChromeSettings,
    pub layout: LayoutSettings,
    pub paper: PaperSettings,
    pub motion: MotionSettings,
    /// EPUB typography; PDFs never read it.
    pub text: TextSettings,
    pub study: StudySettings,
    pub dictionary: DictionarySettings,
    /// Named models and the tasks that use them; keys live apart.
    pub ai: AiSettings,
    pub workspace: WorkspaceSettings,
    /// The library page's layout and order.
    pub library: View,
    pub read_aloud: ReadAloudSettings,
    pub updates: UpdateSettings,
    /// Space: the vocab route's cap on a word's tries.
    pub space: SpaceSettings,
    /// Online catalogs for the OPDS browser.
    pub opds: OpdsSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: SCHEMA_VERSION,
            appearance: Appearance::default(),
            user_presets: Vec::new(),
            chrome: ChromeSettings::default(),
            layout: LayoutSettings::default(),
            paper: PaperSettings::default(),
            motion: MotionSettings::default(),
            text: TextSettings::default(),
            study: StudySettings::default(),
            dictionary: DictionarySettings::default(),
            ai: AiSettings::default(),
            workspace: WorkspaceSettings::default(),
            library: View::default(),
            read_aloud: ReadAloudSettings::default(),
            updates: UpdateSettings::default(),
            space: SpaceSettings::default(),
            opds: OpdsSettings::default(),
        }
    }
}

impl Settings {
    /// Pulls every value into its range; runs on load and on every edit.
    pub fn sanitize(&mut self) {
        self.version = SCHEMA_VERSION;
        self.chrome.sanitize();
        self.appearance.sanitize();
        self.layout.sanitize();
        self.text.sanitize();
        self.study.sanitize();
        self.dictionary.sanitize();
        self.ai.sanitize();
        self.workspace.sanitize();
        if !self.appearance.backdrop.is_some() {
            self.workspace.independent_backdrops = false;
        }
        self.library.sanitize();
        self.read_aloud.sanitize();
        self.space.sanitize();
        self.opds.sanitize();
        let builtin: Vec<String> = builtin_presets().into_iter().map(|p| p.id).collect();
        self.user_presets.retain(|p| {
            !p.id.trim().is_empty() && !p.name.trim().is_empty() && !builtin.contains(&p.id)
        });
        for p in &mut self.user_presets {
            p.appearance.sanitize();
        }
    }

    /// Keeps `look` as a preset; a blank name saves nothing.
    pub fn save_preset(&mut self, name: &str, group: &str, look: Appearance) -> Option<String> {
        let name = name.trim();
        if name.is_empty() {
            return None;
        }
        let id = preset_id(name, &self.user_presets);
        let mut appearance = look;
        appearance.sanitize();
        self.user_presets.push(Preset {
            id: id.clone(),
            name: name.to_owned(),
            group: group.trim().to_owned(),
            appearance,
        });
        Some(id)
    }

    /// Only the user's own go; a built-in id deletes nothing.
    pub fn delete_preset(&mut self, id: &str) {
        self.user_presets.retain(|p| p.id != id);
    }

    /// Sets the field at dotted `path` to JSON `value`, then sanitizes.
    pub fn set_path(&mut self, path: &str, value: &str) -> Result<(), String> {
        // Explicit RGB writes select fixed colours.
        let fixed_dim_color = path == "appearance.backdrop_dim_color";
        let mut tree = serde_json::to_value(&*self).map_err(|e| e.to_string())?;
        let pointer = format!("/{}", path.replace('.', "/"));
        let slot = tree
            .pointer_mut(&pointer)
            .ok_or(format!("no setting {path}"))?;
        *slot = serde_json::from_str(value).map_err(|e| format!("{path}: {e}"))?;
        *self = serde_json::from_value(tree).map_err(|e| format!("{path}: {e}"))?;
        if fixed_dim_color {
            self.appearance.backdrop_dim_follow_theme = false;
        }
        self.sanitize();
        Ok(())
    }

    /// Built-ins first, then the user's own: the menu's order.
    pub fn all_presets(&self) -> Vec<Preset> {
        let mut all = builtin_presets();
        all.extend(self.user_presets.iter().cloned());
        all
    }
}

/// `f32::clamp` that also turns NaN and infinities into `fallback`.
pub(crate) fn clamp(v: f32, lo: f32, hi: f32, fallback: f32) -> f32 {
    if v.is_finite() {
        v.clamp(lo, hi)
    } else {
        fallback
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dim_colour_writes_release_theme_and_the_link_persists() {
        let mut s = Settings::default();
        let surface = s.appearance.ui_tokens().surface;
        s.appearance.select_theme_backdrop_dim(surface);
        s.set_path("appearance.backdrop_dim_color", "\"#010203\"")
            .unwrap();
        assert!(!s.appearance.backdrop_dim_follow_theme);
        assert_eq!(
            s.appearance.backdrop_dim_color,
            mareader_appearance::Rgb(1, 2, 3)
        );

        s.set_path("appearance.backdrop_dim_follow_theme", "true")
            .unwrap();
        assert!(s.appearance.backdrop_dim_follow_theme);
        assert_eq!(
            s.appearance.backdrop_dim_color,
            s.appearance.ui_tokens().surface
        );
        let json = serde_json::to_string(&s).unwrap();
        let back: Settings = serde_json::from_str(&json).unwrap();
        assert!(back.appearance.backdrop_dim_follow_theme);
        assert_eq!(
            back.appearance.backdrop_dim_color,
            back.appearance.ui_tokens().surface
        );
    }

    #[test]
    fn fixed_dim_presets_and_links_survive_save_and_reload() {
        let fixed = mareader_appearance::Rgb(7, 8, 9);
        let mut saved = Settings::default();
        saved.appearance.select_backdrop_dim_color(fixed);
        saved.appearance.backdrop_dim_strength = 37;
        saved
            .save_preset("Fixed custom", "", saved.appearance)
            .unwrap();

        let back = load(&to_json(&saved)).settings;
        assert!(!back.appearance.backdrop_dim_follow_theme);
        assert_eq!(back.appearance.backdrop_dim_color, fixed);
        assert!(!back.user_presets[0].appearance.backdrop_dim_follow_theme);
        assert_eq!(back.user_presets[0].appearance.backdrop_dim_color, fixed);

        let surface = back.appearance.ui_tokens().surface;
        let mut linked = back;
        linked.appearance.select_theme_backdrop_dim(surface);
        linked.appearance.backdrop_dim_strength = 42;
        let back = load(&to_json(&linked)).settings;
        assert!(back.appearance.backdrop_dim_follow_theme);
        assert_eq!(
            back.appearance.backdrop_dim_color,
            back.appearance.ui_tokens().surface
        );
        assert_eq!(back.appearance.backdrop_dim_strength, 42);
        assert!(!back.user_presets[0].appearance.backdrop_dim_follow_theme);
        assert_eq!(back.user_presets[0].appearance.backdrop_dim_color, fixed);
    }

    #[test]
    fn a_path_sets_one_field_and_rejects_unknown_ones() {
        let mut s = Settings::default();
        s.set_path("layout.page_indicator", "false").unwrap();
        assert!(!s.layout.page_indicator);
        s.set_path("text.font_size", "999").unwrap();
        assert!(s.text.font_size < 999.0, "sanitized");
        assert!(s.set_path("layout.nothing_here", "true").is_err());
        assert!(s.set_path("layout.page_indicator", "\"yes\"").is_err());
        assert!(!s.layout.page_indicator, "a failed set changes nothing");
    }

    #[test]
    fn frosted_glass_and_scrollbar_fields_round_trip() {
        let mut s = Settings::default();
        assert!(!s.layout.frosted_glass);
        assert!(s.layout.scrollbars.ui);
        assert!(s.layout.scrollbars.modals);
        assert!(s.layout.scrollbars.menus);

        s.set_path("layout.frosted_glass", "true").unwrap();
        s.set_path("layout.scrollbars.ui", "false").unwrap();
        s.set_path("layout.scrollbars.modals", "false").unwrap();
        s.set_path("layout.scrollbars.menus", "false").unwrap();
        let back = load(&to_json(&s)).settings;
        assert!(back.layout.frosted_glass);
        assert!(!back.layout.scrollbars.ui);
        assert!(!back.layout.scrollbars.modals);
        assert!(!back.layout.scrollbars.menus);
    }

    #[test]
    fn a_round_trip_keeps_every_field() {
        let mut s = Settings::default();
        s.chrome.sidebar_overlay = true;
        s.chrome.space_sidebar_width = Some(320.0);
        s.motion.zoom = false;
        s.text.font_size = 21.0;
        s.text.serif_font = FontChoice::System(SystemFont::Georgia);
        s.workspace.look.outline_color = Swatch::Custom;
        s.dictionary.langs = vec!["en-my".into()];
        s.library.layout = mareader_library::Layout::List;
        s.library.columns = Some(4);
        s.read_aloud.rate = 1.5;
        s.read_aloud.skip_notes = true;
        s.library.set_sort(mareader_library::SortKey::Author);
        let back = load(&to_json(&s)).settings;
        assert_eq!(back, s);
    }

    #[test]
    fn a_library_view_out_of_range_or_missing_loads_sane() {
        let s = load(r#"{"version":2,"library":{"columns":99,"sort":"title"}}"#).settings;
        assert_eq!(s.library.columns, Some(mareader_library::COLUMNS_MAX));
        assert_eq!(s.library.sort, mareader_library::SortKey::Title);
        let old = load(r#"{"version":2}"#).settings;
        assert_eq!(old.library, mareader_library::View::default());
    }

    #[test]
    fn a_space_cap_starts_at_thirty_and_never_leaves_its_range() {
        let mut s = Settings::default();
        assert_eq!(s.space.kept_tries, 30);
        assert_eq!(s.space.mode, mareader_library::CapMode::Even);
        s.set_path("space.kept_tries", "250").unwrap();
        assert_eq!(s.space.kept_tries, SpaceSettings::KEPT_MAX);
        s.set_path("space.kept_tries", "1").unwrap();
        assert_eq!(s.space.kept_tries, SpaceSettings::KEPT_MIN);
        s.set_path("space.mode", "\"oldest\"").unwrap();
        assert_eq!(s.space.mode, mareader_library::CapMode::Oldest);
        assert_eq!(s.space.cap().kept, usize::from(SpaceSettings::KEPT_MIN));
        let back = load(&to_json(&s)).settings.space;
        assert_eq!(back, s.space, "it survives a save");
    }

    #[test]
    fn presets_save_trimmed_and_delete_by_id() {
        let mut s = Settings::default();
        let look = Appearance {
            tint_strength: 40,
            ..Appearance::default()
        };
        assert_eq!(s.save_preset("  ", "Night", look), None);
        let id = s.save_preset(" Night owl ", " Evening ", look);
        assert_eq!(id.as_deref(), Some("night-owl"));
        let again = s.save_preset("Night owl", "", look);
        assert_eq!(again.as_deref(), Some("night-owl-2"));
        let saved = s.user_presets.first();
        let fields = saved.map(|p| (p.name.as_str(), p.group.as_str(), p.appearance));
        assert_eq!(fields, Some(("Night owl", "Evening", look)));
        s.delete_preset("sepia");
        s.delete_preset("night-owl");
        let ids: Vec<_> = s.user_presets.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["night-owl-2"]);
        assert_eq!(s.all_presets().len(), builtin_presets().len() + 1);
    }

    #[test]
    fn no_window_picture_turns_independent_backdrops_off() {
        let mut s = Settings::default();
        s.workspace.independent_backdrops = true;
        s.sanitize();
        assert!(!s.workspace.independent_backdrops);
        s.workspace.backdrop_window = true;
        s.workspace.independent_backdrops = true;
        s.sanitize();
        assert!(!s.workspace.independent_backdrops);
        assert!(s.workspace.backdrop_window, "window mode survives none");
        s.appearance.backdrop = mareader_appearance::BackdropChoice::Builtin(0);
        s.workspace.backdrop_window = false;
        s.workspace.independent_backdrops = true;
        s.sanitize();
        assert!(
            s.workspace.independent_backdrops,
            "a picture keeps independence"
        );
    }

    #[test]
    fn sanitize_clamps_and_drops_bad_presets() {
        let mut s = Settings::default();
        s.layout.page_margin = f32::NAN;
        s.workspace.look.gap = 99.0;
        s.read_aloud.rate = f32::NAN;
        s.read_aloud.pitch = 9.0;
        s.read_aloud.engine = " ".into();
        s.read_aloud.speech_memory_mb = 0;
        s.read_aloud.model_idle_min = 7;
        let knobs = [("expression", 0.5), ("rhythm", f32::NAN), ("wild", 99.0)];
        let knobs = knobs.map(|(k, v)| (k.to_owned(), v)).into();
        s.read_aloud.knobs.insert("piper".into(), knobs);
        s.read_aloud
            .knobs
            .insert("gone".into(), [("x".into(), -1.0)].into());
        let mut shadow = builtin_presets().remove(0);
        shadow.name = "Mine".into();
        s.user_presets = vec![shadow];
        s.sanitize();
        assert_eq!(s.layout.page_margin, 0.0);
        assert_eq!(s.workspace.look.gap, PaneLook::MAX_GAP);
        assert_eq!(s.read_aloud.rate, 1.0);
        assert_eq!(s.read_aloud.pitch, 2.0);
        assert_eq!(s.read_aloud.engine, "system");
        assert_eq!(s.read_aloud.speech_memory_mb, 16);
        assert_eq!(s.read_aloud.model_idle_min, 2, "only offered times");
        let kept = [("piper".into(), [("expression".into(), 0.5)].into())].into();
        assert_eq!(s.read_aloud.knobs, kept, "only numbers in range stay");
        s.read_aloud.engine = "piper".into();
        assert_eq!(s.read_aloud.knobs().get("expression"), Some(&0.5));
        s.read_aloud.model_idle_min = 0;
        assert_eq!(s.read_aloud.model_idle(), None);
        s.read_aloud.model_idle_min = 5;
        assert_eq!(s.read_aloud.model_idle().map(|d| d.as_secs()), Some(300));
        assert!(s.user_presets.is_empty(), "a built-in id can't be shadowed");
    }
}
