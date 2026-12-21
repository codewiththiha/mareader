//! Round 2 polish: shared edges, exact toolbar width, hand cursors, cover
//! click-to-replace, readable disabled buttons, and lookup attention flow.

use egui::CursorIcon;
use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use mareader_engine::library::{Action, CatalogCandidate, CatalogQuery};

use super::*;
use crate::common::shown;

/// Opens the editor over the raven; the tempdir must outlive the test.
fn open_editor(h: &mut Harness<'static, MareaderApp>) -> (tempfile::TempDir, BookId) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Shelf");
    let path = put(&root, "raven.epub", &raven_bytes());
    act(h, read_in(root));
    let book = library(h).book_at(&path).unwrap();
    act(h, Action::AskMetaEdit(book));
    shown(h, "Edit Metadata");
    (dir, book)
}

/// The cursor after hovering the node `label`.
fn hover_cursor(h: &mut Harness<'static, MareaderApp>, label: &str) -> CursorIcon {
    h.get_by_label(label).scroll_to_me();
    h.run();
    h.get_by_label(label).hover();
    h.run();
    h.get_by_label(label).hover();
    h.run();
    h.output().platform_output.cursor_icon
}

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
    let search = h.get_by_role_and_label(Role::Button, "Search");
    search.hover();
    h.run();
    assert_eq!(
        h.output().platform_output.cursor_icon,
        CursorIcon::PointingHand
    );
}

#[test]
fn details_actions_show_hand_cursors() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Shelf");
    let path = put(&root, "raven.epub", &raven_bytes());
    let mut h = reader(&[("library", "show")]);
    act(&mut h, read_in(root));
    let book = library(&h).book_at(&path).unwrap();
    act(&mut h, Action::SeedCatalog);
    act(&mut h, Action::AskBookDetails(book));
    shown(&mut h, "Book Details");
    for label in [
        "Delete Statistics",
        "Edit details",
        "Back up",
        "Delete book",
        "Book menu",
        "Close sheet",
    ] {
        assert_eq!(
            hover_cursor(&mut h, label),
            CursorIcon::PointingHand,
            "{label} must show a hand cursor"
        );
    }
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
fn fresh_lookup_results_raise_a_toast_and_a_review_header() {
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
    assert!(
        h.query_by_label("Metadata retrieved — review the changes to merge")
            .is_some(),
        "the completion toast must appear"
    );
    assert!(
        h.query_by_label("Retrieved from the catalog — 1 to review")
            .is_some(),
        "the review header must appear"
    );
}
