//! Command registry and script parameter parsing checks.

mod cases;

use std::sync::Arc;

use mareader_engine::command::Command;
use mareader_engine::command_spec::{SPECS, by_id};
use mareader_engine::export::Format;
use mareader_engine::host::Fake;
use mareader_engine::route::Route;
use mareader_engine::session::Session;
use serde_json::Value;

use cases::{cases, unscripted_variants};

fn session() -> Session {
    Session::new(Arc::new(Fake::default()), Arc::new(|| {}))
}

fn every_variant(at: &Session) -> Vec<Command> {
    let mut seen = std::collections::BTreeSet::new();
    let mut intents: Vec<Command> = cases(at)
        .into_iter()
        .filter_map(|(id, _, cmd)| seen.insert(id).then_some(cmd))
        .collect();
    intents.extend(unscripted_variants());
    intents
}

const BARE: &[&str] = &[
    "page.autoscroll",
    "page.first",
    "page.last",
    "read.stop",
    "read.toggle",
    "route.back",
    "route.forward",
    "voice.stop-try",
    "voice.try",
    "word.stop",
];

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

#[test]
fn every_variant_has_a_row() {
    let at = session();
    let intents = every_variant(&at);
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

#[test]
fn a_row_says_which_page_takes_its_command() {
    let at = session();
    let routes = [
        Route::Reader,
        Route::Library,
        Route::Dictionary,
        Route::Space,
    ];
    for intent in every_variant(&at) {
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

#[test]
fn the_params_a_script_sends_build_the_command_it_names() {
    let at = session();
    for (id, params, want) in cases(&at) {
        let Some(spec) = by_id(id) else {
            panic!("no row for {id}");
        };
        let held: Value = serde_json::from_str(params).expect("the case is JSON");
        assert_eq!((spec.parse)(&at, &held), Ok(want), "{id} from {params}");
    }
}

#[test]
fn a_key_holding_the_wrong_thing_says_what_it_wanted() {
    let at = session();
    let spec = by_id("page.go").expect("a row");
    let Err(why) = (spec.parse)(&at, &serde_json::json!({ "page": "three" })) else {
        panic!("a page number in words built a command");
    };
    assert!(
        why.contains("page") && why.contains("whole number"),
        "{why}"
    );
}

#[test]
fn an_ask_a_script_cannot_send_names_the_ones_it_can() {
    let at = session();
    let spec = by_id("library.act").expect("a row");
    let held = serde_json::json!({ "action": "unknown_ask" });
    let Err(why) = (spec.parse)(&at, &held) else {
        panic!("an ask no script can send built a command");
    };
    assert!(
        why.contains("library.act") && why.contains("show_add"),
        "{why}"
    );
}

#[test]
fn export_write_renders_active_pane_when_contents_omitted() {
    let at = session();
    let spec = by_id("export.write").expect("a row");
    let held = serde_json::json!({ "format": "markdown" });
    let Ok(Command::Export {
        name,
        format,
        contents,
    }) = (spec.parse)(&at, &held)
    else {
        panic!("export.write without contents failed to parse");
    };
    assert_eq!(format, Format::Markdown);
    assert!(name.ends_with(".md"), "{name}");
    assert!(contents.contains("# notes"), "{contents}");
}
