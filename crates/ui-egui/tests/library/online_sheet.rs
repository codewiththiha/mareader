//! The Online Library sheet: a short view must not shrink the card for good.

use egui_kittest::kittest::Queryable as _;
use mareader_engine::command::Command;
use mareader_engine::opds::Action as OpdsAction;
use mareader_settings::Catalog;

use super::*;

/// Two saved catalogs, checked, as the sheet lists them.
fn seed_catalogs(h: &mut Harness<'static, MareaderApp>) {
    let app = h.state_mut();
    let mut settings = app.settings().clone();
    settings.opds.catalogs = vec![
        Catalog {
            id: "one".to_owned(),
            name: "Project Gutenberg".to_owned(),
            url: "https://example.org/opds".to_owned(),
            ..Catalog::default()
        },
        Catalog {
            id: "two".to_owned(),
            name: "Calibre Server".to_owned(),
            url: "https://calibre.example/opds".to_owned(),
            ..Catalog::default()
        },
    ];
    app.set_settings(settings);
    app.seed_opds_checked("one");
    app.seed_opds_checked("two");
}

#[test]
fn returning_from_the_form_restores_the_list_height() {
    let mut h = reader(&[("library", "show")]);
    h.set_size(egui::vec2(1200.0, 800.0));
    seed_catalogs(&mut h);
    h.state_mut()
        .queue(Sent::Engine(Command::Opds(OpdsAction::ShowCatalogs)));
    h.run_steps(16);
    let tall_top = h.get_by_label("Online Library").rect().center().y;
    h.get_by_label("+ Add Catalog").click();
    h.run_steps(12);
    let short_top = h.get_by_label("Add Catalog").rect().center().y;
    assert!(
        short_top > tall_top + 100.0,
        "{tall_top} -> {short_top}: the form card is shorter"
    );
    h.get_by_label("Close sheet").click();
    h.run_steps(16);
    let back_top = h.get_by_label("Online Library").rect().center().y;
    assert!(
        (back_top - tall_top).abs() < 40.0,
        "{tall_top} -> {back_top}: the list height is restored"
    );
}
