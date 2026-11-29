//! Space Notes selection modal behavior.

use mareader_library::{BookId, MarkId};

use super::{Item, Selection};

#[test]
fn escape_cancels_show_in_book_without_navigating() {
    let mut selection = Selection::default();
    selection.ask_open(Item::Mark(MarkId(7)), BookId(3));

    assert!(selection.escape());
    assert!(selection.open.is_none());
    assert!(!selection.escape());
}

#[test]
fn escape_cancels_delete_but_keeps_the_selection() {
    let mut selection = Selection::default();
    let item = Item::Mark(MarkId(7));
    selection.picked.insert(item);
    selection.delete = Some((vec![item], true));

    assert!(selection.escape());
    assert!(selection.delete.is_none());
    assert!(selection.selected(item));
}
