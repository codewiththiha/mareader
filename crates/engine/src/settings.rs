//! What the settings window is showing: a tab's name, not its drawing.

pub mod search;

/// Which page of the settings window is open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    /// Colours, a book's text and a PDF's paper.
    #[default]
    Appearance,
    Layout,
    /// The engine, its voice and how books are read aloud.
    ReadAloud,
    /// The pens, the selection menu and the AI's reserved look.
    Highlights,
    Vocabulary,
    Dictionary,
    /// What the AI does: the AI Dictionary, the library, pages.
    Ai,
    /// What the AI does with a selection: the built-ins and the reader's own.
    Skills,
    /// Study mode: its batches, decks and recall.
    Study,
    /// The models tasks ask, and their providers' keys.
    Models,
    Panes,
    /// The master switch, then each motion.
    Motion,
    /// Software update checks, auto-update, and version status.
    Updates,
    /// Live popup-animation tuning; debug builds, unlocked by a flag.
    #[cfg(debug_assertions)]
    Debug,
    /// Preset-presentation experiments; debug builds, unlocked by a flag.
    #[cfg(debug_assertions)]
    Experiments,
    /// A downloaded voice model's voices; shown once it is ready.
    Model(&'static mareader_speech::Model),
}

impl Tab {
    pub const ALL: [Tab; 13] = [
        Tab::Appearance,
        Tab::Layout,
        Tab::ReadAloud,
        Tab::Highlights,
        Tab::Vocabulary,
        Tab::Dictionary,
        Tab::Ai,
        Tab::Skills,
        Tab::Study,
        Tab::Models,
        Tab::Panes,
        Tab::Motion,
        Tab::Updates,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Tab::Appearance => "Appearance",
            Tab::Layout => "Layout",
            Tab::ReadAloud => "Read aloud",
            Tab::Highlights => "Highlights",
            Tab::Vocabulary => "Vocabulary",
            Tab::Dictionary => "Dictionary",
            Tab::Ai => "AI",
            Tab::Skills => "Skills",
            Tab::Study => "Study mode",
            Tab::Models => "AI models",
            Tab::Panes => "Panes",
            Tab::Motion => "Motion",
            Tab::Updates => "Updates",
            #[cfg(debug_assertions)]
            Tab::Debug => "Animation",
            #[cfg(debug_assertions)]
            Tab::Experiments => "Experiments",
            Tab::Model(m) => m.name,
        }
    }

    /// A tab by its name; old names, as Workspace, still work.
    pub fn parse(s: &str) -> Option<Self> {
        let s = s.to_ascii_lowercase();
        match s.as_str() {
            "theme" | "fonts" => Some(Tab::Appearance),
            "animations" => Some(Tab::Motion),
            "workspace" => Some(Tab::Panes),
            "models" => Some(Tab::Models),
            "voices" | "read_aloud" | "speech" => Some(Tab::ReadAloud),
            "update" | "updates" => Some(Tab::Updates),
            "study" | "study_mode" | "study-mode" => Some(Tab::Study),
            "skill" | "selection_ai" => Some(Tab::Skills),
            #[cfg(debug_assertions)]
            "debug" | "animation-debug" | "animation" => Some(Tab::Debug),
            #[cfg(debug_assertions)]
            "experiments" | "experiment" => Some(Tab::Experiments),
            _ => Self::ALL
                .into_iter()
                .find(|t| t.label().eq_ignore_ascii_case(&s)),
        }
    }

    /// The heading the sidebar groups it under.
    pub fn group(self) -> &'static str {
        match self {
            Tab::Appearance | Tab::Layout | Tab::ReadAloud | Tab::Model(_) => "Reading",
            Tab::Highlights | Tab::Vocabulary | Tab::Dictionary => "Study",
            Tab::Ai | Tab::Skills | Tab::Study => "Study",
            Tab::Models | Tab::Panes | Tab::Motion | Tab::Updates => "App",
            #[cfg(debug_assertions)]
            Tab::Debug | Tab::Experiments => "Debug",
        }
    }

    /// Shown away from the books too, in the library and the dictionary.
    pub fn beyond_books(self) -> bool {
        use Tab as T;
        let study = matches!(self, T::Highlights | T::Vocabulary | T::Dictionary);
        let voices = matches!(self, T::ReadAloud | T::Model(_));
        #[cfg(debug_assertions)]
        if matches!(self, T::Debug | T::Experiments) {
            return true;
        }
        study || voices || matches!(self, T::Ai | T::Skills | T::Models | T::Updates)
    }

    /// Every tab always shows, so the list never shifts under the pointer.
    pub fn available(self) -> bool {
        let ai = matches!(self, Tab::Ai | Tab::Skills | Tab::Models);
        #[cfg(debug_assertions)]
        if matches!(self, Tab::Debug | Tab::Experiments) {
            return cfg!(not(target_arch = "wasm32"));
        }
        !(ai || self == Tab::Updates) || cfg!(not(target_arch = "wasm32"))
    }
}
