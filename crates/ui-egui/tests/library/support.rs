//! Drivers shared by the metadata editor suites.

use egui::CursorIcon;
use egui_kittest::kittest::Queryable as _;
use mareader_engine::library::Action;

use super::*;
use crate::common::shown;

/// Opens the editor over the raven; the tempdir must outlive the test.
pub(super) fn open_editor(h: &mut Harness<'static, MareaderApp>) -> (tempfile::TempDir, BookId) {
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
pub(super) fn hover_cursor(h: &mut Harness<'static, MareaderApp>, label: &str) -> CursorIcon {
    h.get_by_label(label).scroll_to_me();
    h.run();
    h.get_by_label(label).hover();
    h.run();
    h.get_by_label(label).hover();
    h.run();
    h.output().platform_output.cursor_icon
}
