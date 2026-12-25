//! Full-width page scrolling: one scroll container flush at the window
//! edge, the wheel working over the empty margins beside the column.

use mareader_engine::command::Command;
use mareader_engine::opds::{Action as OpdsAction, Feed, Publication};
use mareader_settings::Catalog;

use super::*;

use crate::common::{shown_in, wheel};

/// The first rect a label paints, for before/after comparisons.
fn rect_of(h: &Harness<'static, MareaderApp>, label: &str) -> Option<egui::Rect> {
    h.query_all_by_label(label).next().map(|node| node.rect())
}

#[test]
fn the_library_grid_scrolls_from_both_margins() {
    let mut h = reader(&[("library", "show")]);
    h.set_size(egui::vec2(1200.0, 800.0));
    for i in 0..30 {
        h.state_mut()
            .seed_library_shelf(&format!("Shelf {i:02}"))
            .expect("the shelf seeds");
    }
    h.run_steps(10);
    assert!(
        shown_in(&h, "Shelf 00", 790.0),
        "the first shelf starts on screen"
    );
    assert!(
        !shown_in(&h, "Shelf 29", 790.0),
        "the last shelf starts below the fold"
    );
    let first = h.get_by_label("Shelf 00").rect();
    let top_before = first.top();
    // Left of the column: empty margin, inside the window.
    wheel(
        &mut h,
        egui::pos2((first.left() - 30.0).max(4.0), first.center().y),
        900.0,
    );
    let moved = h
        .query_by_label("Shelf 00")
        .is_none_or(|node| (top_before - node.rect().top()).abs() > 1.0);
    assert!(moved, "the grid scrolled under a wheel in the left margin");
    // The far-right margin carries the page to its end.
    for _ in 0..16 {
        if shown_in(&h, "Shelf 29", 790.0) {
            break;
        }
        wheel(&mut h, egui::pos2(1190.0, 400.0), 900.0);
    }
    assert!(
        shown_in(&h, "Shelf 29", 790.0),
        "the right margin scrolls the page to its last shelf"
    );
}

#[test]
fn the_opds_page_scrolls_from_both_margins_under_a_fixed_header() {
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
            title: "All Books".to_owned(),
            publications: (0..40)
                .map(|i| Publication {
                    id: format!("urn:example:{i}"),
                    title: format!("Book {i:02}"),
                    ..Publication::default()
                })
                .collect(),
            ..Feed::default()
        },
    );
    app.queue(Sent::Engine(Command::Opds(OpdsAction::Browse(
        "one".to_owned(),
    ))));
    h.run_steps(10);
    assert!(
        shown_in(&h, "Book 00", 790.0),
        "the first book starts on screen"
    );
    assert!(
        !shown_in(&h, "Book 39", 790.0),
        "the last book starts below the fold"
    );
    let header_top = h.get_by_label("All Books").rect().top();
    let first = rect_of(&h, "Book 00").expect("the first book has a rect");
    wheel(
        &mut h,
        egui::pos2((first.left() - 30.0).max(4.0), first.center().y),
        900.0,
    );
    let moved = rect_of(&h, "Book 00").is_none_or(|rect| (first.top() - rect.top()).abs() > 1.0);
    assert!(moved, "the page scrolled under a wheel in the left margin");
    assert_eq!(
        h.get_by_label("All Books").rect().top(),
        header_top,
        "the header stays fixed while the body scrolls"
    );
    for _ in 0..20 {
        if shown_in(&h, "Book 39", 790.0) {
            break;
        }
        wheel(&mut h, egui::pos2(1190.0, 400.0), 1200.0);
    }
    assert!(
        shown_in(&h, "Book 39", 790.0),
        "the right margin scrolls the page to its last book"
    );
    assert_eq!(
        h.get_by_label("All Books").rect().top(),
        header_top,
        "the header is still fixed at the end of the page"
    );
}
