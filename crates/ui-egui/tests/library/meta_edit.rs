//! The metadata editor sheet: locks, edges, cursors, and toast placement.

use egui::CursorIcon;
use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use mareader_engine::library::{Action, CatalogCandidate, CatalogQuery};

use super::support::{hover_cursor, open_editor};
use super::*;
use crate::common::{shown, wheel};

#[test]
fn editor_rows_and_toolbar_share_the_exact_same_edges() {
    let mut h = reader(&[("library", "show")]);
    let (_dir, _book) = open_editor(&mut h);
    let input = |label: &str| h.get_by_role_and_label(Role::TextInput, label).rect();
    let subjects = input("Subjects value");
    let tags = input("Tags value");
    let series = input("Series value");
    let index = input("Series Index value");
    let language = input("Language value");
    let identifier = input("Identifier value");
    // Full rows share the grid's outer edges on both sides.
    for row in [&subjects, &tags] {
        assert!((row.left() - series.left()).abs() < 0.6, "left edge drift");
        assert!(
            (row.right() - index.right()).abs() < 0.6,
            "right edge drift"
        );
        assert!((row.left() - language.left()).abs() < 0.6);
        assert!((row.right() - identifier.right()).abs() < 0.6);
    }
    let cover = h.get_by_label("Replace cover image").rect();
    let replace = h.get_by_label("Replace").rect();
    let lock = h.get_by_label("Lock Cover").rect();
    assert!(
        (replace.left() - cover.left()).abs() < 0.6,
        "toolbar overhangs left"
    );
    assert!(
        (lock.right() - cover.right()).abs() < 0.6,
        "toolbar overhangs right"
    );
    assert!(
        (replace.right() - lock.left()).abs() > 20.0,
        "controls merged"
    );
}

#[test]
fn every_action_shows_a_hand_cursor_never_an_ibeam() {
    let mut h = reader(&[("library", "show")]);
    let (_dir, _book) = open_editor(&mut h);
    // One lock stands, so Unlock All has something to unlock.
    h.get_by_label("Lock Title").click();
    h.run();
    for label in [
        "Replace cover image",
        "Replace",
        "Remove cover",
        "Lock Cover",
        "Auto-Retrieve",
        "Unlock All",
        "Lock All",
        "Save",
        "Cancel",
        "Reset",
        "Unlock Title",
        "Close sheet",
    ] {
        assert_eq!(
            hover_cursor(&mut h, label),
            CursorIcon::PointingHand,
            "{label} must show a hand cursor"
        );
    }
    h.get_by_role_and_label(Role::Button, "Search")
        .scroll_to_me();
    h.run();
    h.get_by_role_and_label(Role::Button, "Search").hover();
    h.run();
    h.get_by_role_and_label(Role::Button, "Search").hover();
    h.run();
    assert_eq!(
        h.output().platform_output.cursor_icon,
        CursorIcon::PointingHand
    );
}

#[test]
fn clicking_the_cover_opens_the_cover_picker_not_a_close() {
    let mut h = reader(&[("library", "show")]);
    let (_dir, _book) = open_editor(&mut h);
    h.get_by_label("Replace cover image").click();
    h.run();
    shown(&mut h, "Edit Metadata");
}

#[test]
fn a_disabled_unlock_all_stays_legible() {
    let mut h = reader(&[("library", "show")]);
    let (_dir, _book) = open_editor(&mut h);
    let unlock = h.get_by_label("Unlock All");
    assert!(unlock.accesskit_node().is_disabled());
    let rect = unlock.rect();
    let image = h.render().unwrap();
    let scale = image.width() as f32 / 900.0;
    let x0 = (rect.left() * scale) as u32;
    let x1 = (rect.right() * scale) as u32;
    let y0 = (rect.top() * scale) as u32;
    let y1 = (rect.bottom() * scale) as u32;
    let mut darkest = 1.0f64;
    let mut lightest = 0.0f64;
    for x in x0..x1.max(x0 + 1) {
        for y in y0..y1.max(y0 + 1) {
            let l = f64::from(crate::common::luma(&image, x, y)) / 255.0;
            darkest = darkest.min(l);
            lightest = lightest.max(l);
        }
    }
    let contrast = (lightest + 0.05) / (darkest + 0.05);
    assert!(
        contrast >= 3.0,
        "disabled Unlock All unreadable: contrast {contrast:.2}"
    );
}

#[test]
fn toasts_never_sit_on_the_modal_buttons() {
    let mut h = reader(&[("library", "show")]);
    let (_dir, book) = open_editor(&mut h);
    let found = library(&h).book(book).unwrap();
    let meta = found.catalog_metadata();
    let query = CatalogQuery {
        title: found.title.value.clone(),
        author: found.author.value.clone().unwrap_or_default(),
        isbn: meta.isbn.clone().unwrap_or_default(),
        language: meta.language.clone().unwrap_or_default(),
    };
    let candidates = vec![CatalogCandidate {
        provider: "Open Library".into(),
        confidence: 92,
        title: format!("{} (catalog edition)", found.title.value),
        author: found.author.value.clone(),
        metadata: Default::default(),
    }];
    h.state_mut().seed_library_lookup(book, query, candidates);
    h.run_steps(10);
    let toast = h
        .get_by_label("Found 1 catalog match — review to merge")
        .rect();
    for label in ["Save", "Cancel", "Reset", "Close sheet"] {
        let other = h.get_by_label(label).rect();
        assert!(
            !toast.intersects(other),
            "the toast must never overlap {label}"
        );
    }
}

#[test]
fn catalog_editor_disables_a_locked_field_and_unlock_all_restores_it() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Shelf");
    let path = put(&root, "raven.epub", &raven_bytes());
    let mut h = reader(&[("library", "show")]);
    act(&mut h, read_in(root));
    let book = library(&h).book_at(&path).unwrap();

    act(&mut h, Action::AskMetaEdit(book));
    shown(&mut h, "Edit Metadata");
    assert!(
        h.query_by_role_and_label(Role::TextInput, "ISBN value")
            .is_some()
    );
    h.get_by_label("Lock Title").click();
    h.run();
    assert!(
        h.get_by_role_and_label(Role::TextInput, "Title value")
            .accesskit_node()
            .is_disabled()
    );
    h.get_by_label("Unlock All").click();
    h.run();
    assert!(h.get_by_label("Unlock All").accesskit_node().is_disabled());
    assert!(
        !h.get_by_role_and_label(Role::TextInput, "Title value")
            .accesskit_node()
            .is_disabled()
    );
    h.get_by_label("Lock Title").click();
    h.run();
    assert!(
        h.get_by_role_and_label(Role::TextInput, "Title value")
            .accesskit_node()
            .is_disabled()
    );
}

#[test]
fn the_editor_saves_its_draft_into_the_library() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Shelf");
    let path = put(&root, "raven.epub", &raven_bytes());
    let mut h = reader(&[("library", "show")]);
    act(&mut h, read_in(root));
    let book = library(&h).book_at(&path).unwrap();
    let was = library(&h).book(book).unwrap().title.value.clone();

    act(&mut h, Action::AskMetaEdit(book));
    shown(&mut h, "Edit Metadata");
    h.get_by_role_and_label(Role::TextInput, "Title value")
        .click();
    h.run();
    h.event(egui::Event::Text(" draft".into()));
    h.run();
    h.get_by_label("Save").click();
    h.run();
    let now = library(&h).book(book).unwrap().title.value.clone();
    assert!(now.ends_with(" draft"));
    assert_ne!(now, was);
}

#[test]
fn the_editor_scroll_spans_the_card_edge() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Shelf");
    let path = put(&root, "raven.epub", &raven_bytes());
    let mut h = reader(&[("library", "show")]);
    act(&mut h, read_in(root));
    let book = library(&h).book_at(&path).unwrap();
    act(&mut h, Action::AskMetaEdit(book));
    shown(&mut h, "Edit Metadata");
    h.run_steps(30);
    let row = h
        .get_by_role_and_label(Role::TextInput, "Subjects value")
        .rect();
    let y = h.get_by_label("Edit Metadata").rect().top() + 400.0;
    let before = row.top();
    wheel(&mut h, egui::pos2(row.right() + 10.0, y), 120.0);
    let after_right = h
        .get_by_role_and_label(Role::TextInput, "Subjects value")
        .rect()
        .top();
    wheel(&mut h, egui::pos2(row.left() - 10.0, y), 120.0);
    let after_left = h
        .get_by_role_and_label(Role::TextInput, "Subjects value")
        .rect()
        .top();
    assert!(before > after_right, "the right margin scrolls the editor");
    assert!(
        after_right > after_left,
        "the left margin scrolls the editor"
    );
}
