//! The registry as a ledger cites it: ids that are dotted and unique, a row
//! for every command there is, and rows that agree with the pages.

use mareader_appearance::Appearance;
use mareader_engine::command::Command;
use mareader_engine::command_spec::SPECS;
use mareader_engine::dict::Download;
use mareader_engine::route::Route;
use mareader_engine::updates::Action as UpdateAction;
use mareader_library::View;
use mareader_workspace::PaneId;

#[test]
fn ids_are_unique_dotted_and_labels_say_something() {
    let mut seen = std::collections::BTreeSet::new();
    for spec in SPECS {
        assert!(seen.insert(spec.id), "duplicate id {}", spec.id);
        assert!(!spec.label.trim().is_empty(), "{} has no label", spec.id);
        let parts: Vec<&str> = spec.id.split('.').collect();
        assert!(parts.len() >= 2, "{} is not dotted", spec.id);
        let named = |part: &str| {
            !part.is_empty()
                && part
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        };
        assert!(parts.iter().all(|p| named(p)), "{} is not dotted", spec.id);
    }
}

/// Builds one value per variant and verifies that each resolves to a spec.
///
/// This also catches orphan rows that the exhaustive id match cannot detect.
#[test]
fn every_variant_has_a_row() {
    let intents = every_variant();
    let mut seen = std::collections::BTreeSet::new();
    for intent in &intents {
        assert!(
            seen.insert(intent.id()),
            "duplicate variant {}",
            intent.id()
        );
        let Some(spec) = intent.spec() else {
            panic!("{} has no row", intent.id());
        };
        assert!(!spec.title.is_empty(), "{} has no title", spec.id);
    }
    assert_eq!(intents.len(), SPECS.len(), "a variant has no row");
}

/// Combines parsed script commands with variants outside the script table.
fn every_variant() -> Vec<Command> {
    let mut intents = crate::forms::scripted_commands();
    intents.extend(unscripted_variants());
    intents
}

/// The rows that read no key at all: a script sends them an empty object.
const BARE: &[&str] = &[
    "page.autoscroll",
    "page.first",
    "page.last",
    "read.stop",
    "read.toggle",
    "voice.stop-try",
    "voice.try",
    "word.stop",
];

#[test]
fn a_row_says_which_keys_it_reads_and_no_more() {
    for spec in SPECS {
        assert_eq!(
            spec.params.is_empty(),
            BARE.contains(&spec.id),
            "{} reads {} key(s)",
            spec.id,
            spec.params.len()
        );
        for (key, kind) in spec.params {
            assert!(
                !key.is_empty() && !kind.is_empty(),
                "{} has a blank",
                spec.id
            );
        }
    }
}

/// A row's `enabled` is `Route::takes` asked of the row, so the two agree on
/// every command and every page: a script can ask before it builds.
#[test]
fn a_row_says_which_page_takes_its_command() {
    let routes = [
        Route::Reader,
        Route::Library,
        Route::Dictionary,
        Route::Space,
    ];
    for intent in every_variant() {
        let Some(spec) = intent.spec() else {
            panic!("{} has no row", intent.id());
        };
        for route in routes {
            assert_eq!(
                (spec.enabled)(route),
                route.takes(&intent),
                "{} on {route:?}",
                spec.id
            );
        }
    }
}

/// Variants that are bare, host-only, or not exercised by `forms::cases`.
fn unscripted_variants() -> Vec<Command> {
    let pane = PaneId(1);
    vec![
        Command::ClosePane(pane),
        Command::Page { forward: true },
        Command::AutoScroll,
        Command::LastPage,
        Command::WordList {
            pane,
            pages: vec![],
        },
        Command::Note(pane),
        Command::Explain(pane),
        Command::LookUp(pane),
        #[cfg(not(target_arch = "wasm32"))]
        Command::AttachVocab(std::path::PathBuf::from("words")),
        Command::Pronunciation(Download::Start),
        Command::ToggleReadAloud,
        Command::StopReadAloud,
        Command::SayWord(String::new()),
        Command::StopSaying,
        Command::TryVoice,
        Command::TryVoiceOf(String::new()),
        Command::StopVoiceTry,
        Command::Batch(Vec::new()),
        Command::SetSettings(Box::default()),
        Command::SetAppearance(Appearance::default()),
        Command::SavePreset {
            name: String::new(),
            group: String::new(),
            look: Appearance::default(),
        },
        Command::SetDictionary(Box::default()),
        Command::SetLibraryView(View::default()),
        Command::SetTitlebarPinned(false),
        Command::Update(UpdateAction::Check { manual: true }),
        #[cfg(not(target_arch = "wasm32"))]
        Command::Ai(mareader_settings::Job::Probe),
    ]
}
