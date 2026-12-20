//! The unified metadata editor's locks, and the book details view.

use egui::accesskit::Role;
use egui_kittest::kittest::Queryable as _;

use super::*;
use crate::common::shown;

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
