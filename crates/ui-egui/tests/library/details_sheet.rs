//! The book details sheet: facts, actions, and the editor entry.

use egui::CursorIcon;
use egui_kittest::kittest::Queryable as _;
use mareader_engine::library::Action;

use super::support::hover_cursor;
use super::*;
use crate::common::shown;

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
fn details_view_lists_the_books_facts_and_opens_the_editor() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Shelf");
    let path = put(&root, "raven.epub", &raven_bytes());
    let mut h = reader(&[("library", "show")]);
    act(&mut h, read_in(root));
    let book = library(&h).book_at(&path).unwrap();

    act(&mut h, Action::SeedCatalog);
    act(&mut h, Action::AskBookDetails(book));
    shown(&mut h, "Book Details");
    assert!(h.query_by_label("Publisher").is_some());
    assert!(h.query_by_label("Penguin Random House").is_some());
    h.get_by_label("Edit details").click();
    h.run();
    shown(&mut h, "Edit Metadata");
}
