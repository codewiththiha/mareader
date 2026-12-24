//! The Online Library sheet: a short view must not shrink the card for good.

use egui_kittest::kittest::Queryable as _;
use mareader_engine::command::Command;
use mareader_engine::opds::{ACQ_REL, Action as OpdsAction, Feed, Link, Publication};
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

use crate::common::click_at;

/// The sheet open over two seeded catalogs.
fn open_sheet() -> Harness<'static, MareaderApp> {
    let mut h = reader(&[("library", "show")]);
    h.set_size(egui::vec2(1200.0, 800.0));
    seed_catalogs(&mut h);
    h.state_mut()
        .queue(Sent::Engine(Command::Opds(OpdsAction::ShowCatalogs)));
    h.run_steps(16);
    h
}

#[test]
fn the_switch_asks_instead_of_browsing() {
    let mut h = open_sheet();
    // The switch is rightmost; its text label shares the name.
    let spots: Vec<_> = h
        .get_all_by_label("Auto-download")
        .map(|node| node.rect())
        .collect();
    let switch = spots
        .into_iter()
        .max_by(|a, b| a.min.x.total_cmp(&b.min.x))
        .expect("a switch on the card");
    click_at(&mut h, switch.center());
    h.run_steps(8);
    h.get_by_label("Enable");
}

#[test]
fn the_menu_opens_instead_of_browsing() {
    let mut h = open_sheet();
    h.get_all_by_label("Catalog options")
        .next()
        .unwrap()
        .click();
    h.run_steps(8);
    h.get_by_label("Edit");
    h.get_by_label("Remove");
}

#[test]
fn the_card_body_still_browses() {
    let mut h = open_sheet();
    h.run_steps(12);
    let name = h
        .get_all_by_label("Project Gutenberg")
        .map(|node| node.rect())
        .min_by(|a, b| a.height().total_cmp(&b.height()))
        .expect("the name");
    click_at(&mut h, name.center());
    h.run_steps(12);
    assert!(
        h.query_by_label("Online Library").is_none(),
        "the sheet closes into the catalog"
    );
}

#[test]
fn switching_views_morphs_the_height() {
    let mut h = open_sheet();
    let tall_top = h.get_by_label("Online Library").rect().center().y;
    h.get_by_label("+ Add Catalog").click();
    let mut mid_top = tall_top;
    for _ in 0..40 {
        h.run_steps(1);
        if let Some(form) = h.query_by_label("Add Catalog") {
            mid_top = form.rect().center().y;
            if mid_top > tall_top + 20.0 {
                break;
            }
        }
    }
    h.run_steps(30);
    let short_top = h.get_by_label("Add Catalog").rect().center().y;
    assert!(
        mid_top > tall_top + 20.0 && mid_top < short_top - 20.0,
        "{tall_top} -> {mid_top} -> {short_top}: shrinking passes through the middle"
    );
    h.get_by_label("Close sheet").click();
    let mut growing_top = short_top;
    for _ in 0..40 {
        h.run_steps(1);
        if let Some(list) = h.query_by_label("Online Library") {
            growing_top = list.rect().center().y;
            if growing_top < short_top - 20.0 {
                break;
            }
        }
    }
    h.run_steps(30);
    let back_top = h.get_by_label("Online Library").rect().center().y;
    assert!(
        growing_top < short_top - 20.0 && growing_top > tall_top + 20.0,
        "{short_top} -> {growing_top} -> {back_top}: growing passes through the middle"
    );
    assert!(
        (back_top - tall_top).abs() < 40.0,
        "{tall_top} -> {back_top}: settles back at the tall height"
    );
}

/// Steps until `label` stops moving, counting only once it has moved.
fn settle_steps(h: &mut Harness<'static, MareaderApp>, label: &str) -> usize {
    let mut last: Option<f32> = None;
    let mut moved = false;
    let mut still = 0;
    for step in 1..=60 {
        h.run_steps(1);
        let Some(node) = h.query_by_label(label) else {
            continue;
        };
        let y = node.rect().center().y;
        if let Some(prev) = last {
            if (y - prev).abs() >= 0.5 {
                moved = true;
                still = 0;
            } else if moved {
                still += 1;
                if still >= 2 {
                    return step;
                }
            }
        }
        last = Some(y);
    }
    61
}

#[test]
fn both_morph_directions_settle_snappily() {
    let mut h = open_sheet();
    h.get_by_label("+ Add Catalog").click();
    let shrink = settle_steps(&mut h, "Add Catalog");
    h.get_by_label("Close sheet").click();
    let grow = settle_steps(&mut h, "Online Library");
    assert!(
        shrink <= 14 && grow <= 14,
        "snappy both ways: shrink {shrink}, grow {grow}"
    );
    assert!(
        (shrink as i32 - grow as i32).abs() <= 4,
        "balanced: shrink {shrink}, grow {grow}"
    );
}

#[test]
fn entering_a_query_searches_the_open_catalog() {
    let mut h = reader(&[("library", "show")]);
    h.set_size(egui::vec2(1200.0, 800.0));
    let catalog = Catalog {
        id: "one".to_owned(),
        name: "Project Gutenberg".to_owned(),
        url: "https://example.org/opds".to_owned(),
        ..Catalog::default()
    };
    let app = h.state_mut();
    let mut settings = app.settings().clone();
    settings.opds.catalogs = vec![catalog.clone()];
    app.set_settings(settings);
    app.seed_opds_feed(
        &catalog,
        "https://example.org/opds",
        Feed {
            title: "Project Gutenberg".to_owned(),
            links: vec![Link {
                href: "https://example.org/opds/search{?query}".to_owned(),
                rels: vec!["search".to_owned()],
                kind: "application/atom+xml".to_owned(),
                title: String::new(),
                templated: true,
            }],
            ..Feed::default()
        },
    );
    app.queue(Sent::Engine(Command::Opds(OpdsAction::Browse(
        "one".to_owned(),
    ))));
    h.run_steps(16);
    h.get_by_label("Search in OPDS Catalog").click();
    h.run_steps(2);
    assert!(
        h.get_by_label("Search in OPDS Catalog").is_focused(),
        "the field takes the click"
    );
    h.get_by_label("Search in OPDS Catalog").type_text("dune");
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(6);
    assert_eq!(
        h.state().session().opds_url(),
        Some("https://example.org/opds/search?query=dune"),
        "Enter searches the catalog"
    );
}

#[test]
fn my_catalog_cards_have_no_browse_button() {
    let h = open_sheet();
    let browses = h.get_all_by_label("Browse \u{203a}").count();
    let adds = h.get_all_by_label("+ Add").count();
    assert!(adds > 0, "popular cards offer Add");
    assert_eq!(
        browses, adds,
        "Browse stays only beside Add on popular cards"
    );
}

#[test]
fn a_lone_popular_card_stays_one_column_wide() {
    let mut h = reader(&[("library", "show")]);
    h.set_size(egui::vec2(1200.0, 800.0));
    let app = h.state_mut();
    let mut settings = app.settings().clone();
    settings.opds.catalogs = mareader_settings::POPULAR[..4]
        .iter()
        .map(|preset| Catalog {
            id: preset.id.to_owned(),
            name: preset.name.to_owned(),
            url: preset.url.to_owned(),
            ..Catalog::default()
        })
        .collect();
    app.set_settings(settings);
    for preset in &mareader_settings::POPULAR[..4] {
        app.seed_opds_checked(preset.id);
    }
    app.queue(Sent::Engine(Command::Opds(OpdsAction::ShowCatalogs)));
    h.run_steps(16);
    let centre = h.get_by_label("Online Library").rect().center().x;
    let add = h.get_by_label("+ Add").rect();
    assert!(
        add.max.x < centre,
        "lone popular Add ends at {} but the modal centre is {centre}: it stretched full width",
        add.max.x
    );
}

#[test]
fn a_plain_catalog_card_is_compact() {
    let h = open_sheet();
    let card_h = h
        .get_all_by_label("Project Gutenberg")
        .map(|node| node.rect().height())
        .fold(0.0f32, f32::max);
    let url = h.get_by_label("https://example.org/opds").rect();
    let gap = h
        .get_all_by_label("Auto-download")
        .map(|node| node.rect())
        .filter(|rect| rect.min.y > url.max.y)
        .map(|rect| rect.min.y - url.max.y)
        .fold(f32::INFINITY, f32::min);
    assert!(card_h <= 124.0, "plain card height {card_h}");
    assert!(gap <= 44.0, "url to toggle gap {gap}");
}

/// A detail page whose download stands partway, as the worker would leave it.
fn open_downloading_detail(landing: bool) -> Harness<'static, MareaderApp> {
    let mut h = reader(&[("library", "show")]);
    h.set_size(egui::vec2(1200.0, 800.0));
    let catalog = Catalog {
        id: "one".to_owned(),
        name: "Project Gutenberg".to_owned(),
        url: "https://example.org/opds".to_owned(),
        ..Catalog::default()
    };
    {
        let app = h.state_mut();
        let mut settings = app.settings().clone();
        settings.opds.catalogs = vec![catalog.clone()];
        app.set_settings(settings);
        app.seed_opds_feed(
            &catalog,
            "https://example.org/opds",
            Feed {
                title: "Project Gutenberg".to_owned(),
                publications: vec![Publication {
                    id: "urn:example:1".to_owned(),
                    title: "A Book".to_owned(),
                    updated: "2024-05-01".to_owned(),
                    links: vec![Link {
                        href: "https://example.org/get/1.epub".to_owned(),
                        rels: vec![ACQ_REL.to_owned()],
                        kind: "application/epub+zip".to_owned(),
                        title: String::new(),
                        templated: false,
                    }],
                    ..Publication::default()
                }],
                ..Feed::default()
            },
        );
        if landing {
            app.seed_opds_landing("one", "urn:example:1");
        } else {
            app.seed_opds_downloading("one", "urn:example:1");
        }
        app.queue(Sent::Engine(Command::Opds(OpdsAction::Browse(
            "one".to_owned(),
        ))));
    }
    h.run_steps(8);
    h.state_mut()
        .queue(Sent::Engine(Command::Opds(OpdsAction::OpenPublication {
            key: "urn:example:1".to_owned(),
        })));
    h.run_steps(12);
    h
}

#[test]
fn a_downloading_book_says_downloading() {
    let h = open_downloading_detail(false);
    h.get_by_label("Downloading\u{2026}");
    assert!(
        h.query_by_label("Download EPUB").is_none(),
        "the button does not come back while the download runs"
    );
}

#[test]
fn a_landing_book_says_saving() {
    let h = open_downloading_detail(true);
    h.get_by_label("Saving\u{2026}");
    assert!(
        h.query_by_label("Download EPUB").is_none(),
        "the button does not come back while the book lands"
    );
}
