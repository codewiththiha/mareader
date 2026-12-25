//! The book details sheet: facts, actions, and the editor entry.

use egui::CursorIcon;
use egui_kittest::kittest::Queryable as _;
use mareader_engine::library::Action;

use super::support::hover_cursor;
use super::*;
use crate::common::{shown, wheel};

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

#[test]
fn a_book_card_keeps_its_size_after_a_question() {
    let mut h = reader(&[("books", "4"), ("library", "show")]);
    let (a, b) = (new_shelf(&mut h, "A"), new_shelf(&mut h, "B"));
    let (kept, moving) = (book_id(&h, 0), book_id(&h, 1));
    let name = title_of(&h, 0);
    act(&mut h, Action::Rename(Named::Book(moving), name.clone()));
    shelve(&mut h, file(&[kept], None, Some(a), false));
    shelve(&mut h, file(&[moving], None, Some(b), false));
    shelve(&mut h, file(&[moving], Some(b), Some(a), false));
    h.get_by_label("As new").click();
    h.run();
    act(&mut h, Action::SeedCatalog);
    act(&mut h, Action::AskBookDetails(kept));
    shown(&mut h, "Book Details");
    let wide = h.get_by_label("Delete Statistics").rect().width();
    assert!(wide >= 500.0, "the card keeps its content box");
}

#[test]
fn opening_the_editor_keeps_the_details_height() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Shelf");
    let path = put(&root, "raven.epub", &raven_bytes());
    let mut h = reader(&[("library", "show")]);
    h.set_size(egui::vec2(1200.0, 1600.0));
    act(&mut h, read_in(root));
    let book = library(&h).book_at(&path).unwrap();
    act(&mut h, Action::SeedCatalog);
    act(&mut h, Action::AskBookDetails(book));
    shown(&mut h, "Book Details");
    h.run_steps(30);
    let detail_top = h.get_by_label("Book Details").rect().center().y;
    h.get_by_label("Edit details").click();
    let mut worst: f32 = 0.0;
    for _ in 0..40 {
        h.run_steps(1);
        if let Some(editor) = h.query_by_label("Edit Metadata") {
            worst = worst.max((editor.rect().center().y - detail_top).abs());
        }
    }
    h.run_steps(30);
    let editor_top = h.get_by_label("Edit Metadata").rect().center().y;
    assert!(
        worst < 64.0,
        "{detail_top} -> worst {worst} -> {editor_top}: the height never jumps"
    );
    assert!(
        (editor_top - detail_top).abs() < 64.0,
        "{detail_top} -> {editor_top}: the editor settles near the details height"
    );
}

#[test]
fn the_details_scroll_spans_the_card_edge() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Shelf");
    let path = put(&root, "raven.epub", &raven_bytes());
    let mut h = reader(&[("library", "show")]);
    h.set_size(egui::vec2(1200.0, 560.0));
    act(&mut h, read_in(root));
    let book = library(&h).book_at(&path).unwrap();
    act(&mut h, Action::SeedCatalog);
    act(&mut h, Action::AskBookDetails(book));
    shown(&mut h, "Book Details");
    h.run_steps(30);
    let row = h.get_by_label("Delete Statistics").rect();
    let y = h.get_by_label("Book Details").rect().top() + 400.0;
    let before = row.top();
    wheel(&mut h, egui::pos2(row.right() + 10.0, y), 120.0);
    let after_right = h.get_by_label("Delete Statistics").rect().top();
    wheel(&mut h, egui::pos2(row.left() - 10.0, y), 120.0);
    let after_left = h.get_by_label("Delete Statistics").rect().top();
    assert!(
        before > after_right,
        "{before} -> {after_right}: the right margin scrolls the details"
    );
    assert!(
        after_right > after_left,
        "{after_right} -> {after_left}: the left margin scrolls the details"
    );
}
