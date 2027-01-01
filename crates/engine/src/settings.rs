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
    /// Every job that asks for a language, in one list.
    Languages,
    /// What the AI does: the AI Dictionary, the library, pages.
    Ai,
    /// What the AI does with a selection: the built-ins and the reader's own.
    Skills,
    /// Study mode: its batches, decks and recall.
    Study,
    /// Space: how many tries a word keeps, and which go first.
    Space,
    /// The models tasks ask, and their providers' keys.
    Models,
    Panes,
    /// The master switch, then each motion.
    Motion,
    /// Software update checks, auto-update, and version status.
    Updates,
    Shortcuts,
    /// The app, its version, project links, and support.
    About,
    /// Live popup-animation tuning; debug builds, unlocked by a flag.
    #[cfg(debug_assertions)]
    Debug,
    /// A downloaded voice model's voices; shown once it is ready.
    Model(&'static mareader_speech::Model),
}

impl Tab {
    pub const ALL: [Tab; 17] = [
        Tab::Appearance,
        Tab::Layout,
        Tab::ReadAloud,
        Tab::Highlights,
        Tab::Vocabulary,
        Tab::Dictionary,
        Tab::Languages,
        Tab::Ai,
        Tab::Skills,
        Tab::Study,
        Tab::Space,
        Tab::Models,
        Tab::Panes,
        Tab::Motion,
        Tab::Updates,
        Tab::Shortcuts,
        Tab::About,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Tab::Appearance => "Appearance",
            Tab::Layout => "Layout",
            Tab::ReadAloud => "Read aloud",
            Tab::Highlights => "Highlights",
            Tab::Vocabulary => "Vocabulary",
            Tab::Dictionary => "Dictionary",
            Tab::Languages => "Languages",
            Tab::Ai => "AI",
            Tab::Skills => "Skills",
            Tab::Study => "Study mode",
            Tab::Space => "Vocab",
            Tab::Models => "AI models",
            Tab::Panes => "Panes",
            Tab::Motion => "Motion",
            Tab::Updates => "Updates",
            Tab::Shortcuts => "Shortcuts",
            Tab::About => "About",
            #[cfg(debug_assertions)]
            Tab::Debug => "Debug",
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
            "language" | "languages" => Some(Tab::Languages),
            "update" | "updates" => Some(Tab::Updates),
            "study" | "study_mode" | "study-mode" => Some(Tab::Study),
            "vocab" | "space" | "tries" => Some(Tab::Space),
            "keys" | "keyboard" => Some(Tab::Shortcuts),
            "skill" | "selection_ai" => Some(Tab::Skills),
            #[cfg(debug_assertions)]
            "debug" | "animation-debug" => Some(Tab::Debug),
            _ => Self::ALL
                .into_iter()
                .find(|t| t.label().eq_ignore_ascii_case(&s)),
        }
    }

    /// The heading the sidebar groups it under.
    pub fn group(self) -> &'static str {
        match self {
            Tab::Appearance | Tab::Layout | Tab::ReadAloud | Tab::Model(_) => "Reading",
            Tab::Highlights | Tab::Vocabulary | Tab::Dictionary | Tab::Languages => "Study",
            Tab::Ai | Tab::Skills | Tab::Study => "Study",
            Tab::Space => "Space",
            Tab::Models | Tab::Panes | Tab::Motion | Tab::Updates | Tab::Shortcuts => "App",
            Tab::About => "App",
            #[cfg(debug_assertions)]
            Tab::Debug => "App",
        }
    }

    /// Shown away from the books too, in the library and the dictionary.
    pub fn beyond_books(self) -> bool {
        use Tab as T;
        let study = matches!(
            self,
            T::Highlights | T::Vocabulary | T::Dictionary | T::Languages
        );
        let voices = matches!(self, T::ReadAloud | T::Model(_));
        #[cfg(debug_assertions)]
        if self == T::Debug {
            return true;
        }
        study
            || voices
            || matches!(
                self,
                T::Ai | T::Skills | T::Models | T::Updates | T::Space | T::Shortcuts
            )
            || self == T::About
    }

    /// Every tab always shows, so the list never shifts under the pointer.
    pub fn available(self) -> bool {
        let ai = matches!(self, Tab::Ai | Tab::Skills | Tab::Models);
        #[cfg(debug_assertions)]
        if self == Tab::Debug {
            return cfg!(not(target_arch = "wasm32"));
        }
        !(ai || self == Tab::Updates) || cfg!(not(target_arch = "wasm32"))
    }
}
