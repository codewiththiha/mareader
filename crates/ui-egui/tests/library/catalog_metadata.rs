//! App-owned metadata details and their ephemeral editing locks.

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

    act(&mut h, Action::AskCatalogMetadata(book));
    shown(&mut h, "Book details");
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
