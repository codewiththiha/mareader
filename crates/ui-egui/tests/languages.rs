//! The Languages tab: one list of every job, each row its home tab's setting.

use egui_kittest::kittest::Queryable as _;
use mareader_engine::command::Command;
use mareader_engine::settings::Tab;
use mareader_ui_egui::MareaderApp;
use mareader_ui_egui::ui_command::Sent;

use crate::common::reader;

type H = egui_kittest::Harness<'static, MareaderApp>;

/// The reader with the settings window open on `tab`.
fn opened(tab: Tab) -> H {
    let mut h = reader(&[("pdf", "sample:5"), ("animations", "false")]);
    h.state_mut()
        .queue(Sent::Engine(Command::OpenSettings(tab)));
    h.run_steps(4);
    h
}

#[test]
fn the_tab_names_every_job_that_asks_for_a_language() {
    let h = opened(Tab::Languages);
    for row in [
        "Meaning in",
        "Cards in",
        "Translate into",
        "Default language",
    ] {
        h.get_by_label(row);
    }
}

#[test]
fn the_ai_tabs_row_and_this_one_are_one_setting() {
    let mut h = opened(Tab::Languages);
    let mut settings = h.state().settings().clone();
    settings.ai.tasks.explain.language = None;
    settings.ai.tasks.study.language = Some("de".into());
    h.state_mut()
        .queue(Sent::Engine(Command::SetSettings(Box::new(settings))));
    h.run_steps(4);
    // The row's own name opens its picker, as on the home tabs.
    h.get_by_label("Meaning in").click();
    h.run();
    h.event(egui::Event::Text("ital".to_owned()));
    h.run();
    h.key_press(egui::Key::Enter);
    h.run_steps(4);
    assert_eq!(
        h.state().settings().ai.tasks.explain.language.as_deref(),
        Some("it")
    );
    // The AI tab's own row writes the same field back.
    h.state_mut()
        .queue(Sent::Engine(Command::OpenSettings(Tab::Ai)));
    h.run_steps(4);
    h.get_by_label("Meaning in").click();
    h.run();
    h.event(egui::Event::Text("germ".to_owned()));
    h.run();
    h.key_press(egui::Key::Enter);
    h.run_steps(4);
    assert_eq!(
        h.state().settings().ai.tasks.explain.language.as_deref(),
        Some("de")
    );
}

#[test]
fn the_card_language_is_one_row_on_both_tabs() {
    let dir = crate::dictionary::shelf();
    let mut h = crate::dictionary::reader(dir.path());
    let mut settings = h.state().settings().clone();
    settings.dictionary.default_lang = None;
    h.state_mut()
        .queue(Sent::Engine(Command::SetSettings(Box::new(settings))));
    h.state_mut()
        .queue(Sent::Engine(Command::OpenSettings(Tab::Languages)));
    h.run_steps(4);
    h.get_by_label("Default language").click();
    h.run();
    h.event(egui::Event::Text("french".to_owned()));
    h.run();
    h.key_press(egui::Key::Enter);
    h.run_steps(4);
    assert_eq!(
        h.state().settings().dictionary.default_lang.as_deref(),
        Some("fr")
    );
    h.state_mut()
        .queue(Sent::Engine(Command::OpenSettings(Tab::Dictionary)));
    h.run_steps(4);
    crate::common::scroll(&mut h, 1000.0);
    h.get_by_label("Default language");
}

#[test]
fn a_row_leaves_for_the_tab_that_also_holds_it() {
    let mut h = opened(Tab::Languages);
    h.get_by_label("AI ›").click();
    h.run_steps(4);
    assert_eq!(h.state().settings_window().tab(), Tab::Ai);
}

/// Each row opens a list of languages with its search field over it.
#[test]
fn a_language_row_opens_a_list_with_the_search_over_it() {
    let mut h = opened(Tab::Languages);
    let row = h
        .get_all_by_role(egui::accesskit::Role::ComboBox)
        .nth(2)
        .expect("the Translate into list");
    row.click();
    h.run_steps(4);
    assert!(
        h.query_by_label("Find a language").is_none(),
        "no field until something is typed"
    );
    h.event(egui::Event::Text("arab".into()));
    h.run_steps(2);
    let picked = h.get_by_label("Arabic").rect();
    let field = h
        .get_by_role_and_label(egui::accesskit::Role::TextInput, "Find a language")
        .rect();
    assert!(
        field.bottom() <= picked.top(),
        "the field floats above the list: {field:?} {picked:?}"
    );
    assert!(field.width() > 100.0, "the field spans the list: {field:?}");
}
