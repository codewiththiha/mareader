//! Shelves, breadcrumbs, drag-filing, and multi-book selection.

use egui_kittest::kittest::Queryable as _;

use super::*;

#[test]
fn the_breadcrumb_starts_at_home_and_names_its_way_back() {
    let mut h = reader(&[("books", "2"), ("library", "show")]);
    let trail = h.state().library_state().trail();
    assert_eq!(trail.len(), 1, "the top is Home alone");
    assert!(h.query_by_role_and_label(Role::Button, "Home").is_some());
    let outer = new_shelf(&mut h, "Outer");
    shelve(&mut h, ShelfAction::GoTo(Some(outer)));
    let inner = new_shelf(&mut h, "Inner");
    shelve(&mut h, ShelfAction::GoTo(Some(inner)));
    assert!(h.query_by_label("Go back to Outer").is_some());
    let options = h.get_by_label("Inner shelf options");
    options.click();
    h.run();
    assert!(shows(&h, "Rename…") && shows(&h, "Duplicate") && shows(&h, "Remove shelf"));
    assert!(!shows(&h, WATCHED_NOTE), "a hand-made shelf");
    h.get_by_label("Remove shelf").click();
    h.run();
    assert!(library(&h).shelf(inner).is_none());
    assert_eq!(open_shelf(&h), Some(outer));
    h.get_by_label("Outer shelf options");
}

#[test]
fn escape_while_naming_keeps_the_old_name_and_the_page() {
    let mut h = reader(&[("books", "2"), ("library", "show")]);
    from_add_menu(&mut h, "New shelf");
    let id = open_shelf(&h).unwrap();
    rename_from_crumb(&mut h, "New shelf");
    name_field(&h).type_text("Junk");
    h.run();
    h.key_press(egui::Key::Escape);
    h.run();
    assert_eq!(library(&h).shelf(id).unwrap().name.value, "New shelf");
    assert_eq!(h.state().library_state().renaming(), None);
    assert!(h.state().library_showing(), "Escape only ended the naming");
    rename_from_crumb(&mut h, "New shelf");
    assert_eq!(h.state().library_state().renaming(), Some(id));
}

#[test]
fn a_shelf_may_take_a_name_already_beside_it() {
    let mut h = reader(&[("books", "2"), ("library", "show")]);
    new_shelf(&mut h, "Poetry");
    let other = new_shelf(&mut h, "Other");
    act(&mut h, Action::Rename(Named::Shelf(other), "poetry".into()));
    assert_eq!(library(&h).shelf(other).unwrap().name.value, "poetry");
    assert_eq!(library(&h).children(None).len(), 2);
}

#[test]
fn dragging_a_book_onto_a_shelf_files_it_and_says_so() {
    let mut h = reader(&[("books", "4"), ("library", "show")]);
    let shelf = new_shelf(&mut h, "Poetry");
    let title = title_of(&h, 1);
    let book = h.get_by_label(&title).rect().center();
    let target = h.get_by_label("Poetry").rect().center();
    carry(&mut h, book, target);
    release(&mut h, target);
    assert_eq!(
        library(&h).shelves_of(book_id(&h, 1)).len(),
        1,
        "{}",
        toast(&h)
    );
    assert_eq!(toast(&h), format!("Added “{title}” to “Poetry”."));
    assert_eq!(open_shelf(&h), None, "a drop doesn't open the shelf");
    carry(&mut h, book, target);
    release(&mut h, target);
    assert_eq!(toast(&h), format!("“{title}” is already on “Poetry”."));
    assert_eq!(library(&h).shelf_books(shelf).len(), 1);
}

#[test]
fn escape_drops_what_is_carried_and_keeps_the_page() {
    let mut h = reader(&[("books", "4"), ("library", "show")]);
    new_shelf(&mut h, "Poetry");
    let title = title_of(&h, 2);
    let book = h.get_by_label(&title).rect().center();
    let target = h.get_by_label("Poetry").rect().center();
    carry(&mut h, book, target);
    h.key_press(egui::Key::Escape);
    h.run();
    release(&mut h, target);
    assert!(library(&h).shelved().is_empty(), "{}", toast(&h));
    assert!(
        h.state().library_showing(),
        "Escape ended the drag, not the page"
    );
}

#[test]
fn a_shelf_moves_books_between_shelves_or_adds_them_with_alt() {
    let mut h = reader(&[("books", "4"), ("library", "show")]);
    let a = new_shelf(&mut h, "A");
    let b = new_shelf(&mut h, "B");
    let book = book_id(&h, 0);
    shelve(&mut h, file(&[book], None, Some(a), false));
    shelve(&mut h, file(&[book], Some(a), Some(b), false));
    assert!(toast(&h).starts_with("Moved"), "{}", toast(&h));
    assert_eq!(
        library(&h).shelves_of(book).into_iter().collect::<Vec<_>>(),
        [b]
    );
    shelve(&mut h, file(&[book], Some(b), Some(a), true));
    assert_eq!(library(&h).shelves_of(book).len(), 2, "Alt keeps it on B");
    shelve(&mut h, file(&[book], Some(a), None, false));
    assert_eq!(
        library(&h).shelves_of(book).into_iter().collect::<Vec<_>>(),
        [b]
    );
    let shelf = |shelf, to| {
        ShelfAction::Carry(Move {
            books: Vec::new(),
            shelves: vec![shelf],
            links: Vec::new(),
            from: None,
            to,
            keep: false,
            before: None,
        })
    };
    let inner = new_shelf(&mut h, "Inner");
    shelve(&mut h, shelf(inner, Some(b)));
    assert_eq!(toast(&h), "Moved “Inner” to “B”.");
    shelve(&mut h, shelf(b, Some(inner)));
    shelve(&mut h, shelf(b, Some(b)));
    let parent = |id| library(&h).shelf(id).map(|s| s.parent.value);
    assert_eq!(parent(b), Some(None), "B stays at the top");
    assert_eq!(parent(inner), Some(Some(b)));
}

#[test]
fn home_can_leave_shelved_books_to_their_shelves() {
    let mut h = reader(&[("books", "4"), ("library", "show")]);
    let shelf = new_shelf(&mut h, "Poetry");
    let shelved = title_of(&h, 0);
    let first = book_id(&h, 0);
    shelve(&mut h, file(&[first], None, Some(shelf), false));
    assert!(
        h.query_by_label(&shelved).is_some(),
        "everything, by default"
    );
    h.get_by_label("View options").click();
    h.run();
    h.get_by_label("Unshelved").click();
    h.run();
    assert_eq!(h.state().settings().library.home, Home::Unshelved);
    assert!(h.query_by_label(&shelved).is_none());
    assert!(h.query_by_label(&title_of(&h, 1)).is_some());
}

#[test]
fn taking_a_shelf_apart_moves_its_shelves_up() {
    let mut h = reader(&[("books", "4"), ("library", "show")]);
    let outer = new_shelf(&mut h, "Outer");
    shelve(&mut h, ShelfAction::GoTo(Some(outer)));
    shelve(&mut h, ShelfAction::New);
    let inner = open_shelf(&h).unwrap();
    let first = book_id(&h, 0);
    shelve(&mut h, file(&[first], None, Some(outer), false));
    shelve(&mut h, ShelfAction::GoTo(Some(outer)));
    shelve(&mut h, ShelfAction::Apart(outer));
    assert!(library(&h).shelf(outer).is_none());
    assert_eq!(open_shelf(&h), None, "back up to where it was");
    let top: Vec<ShelfId> = library(&h).children(None).iter().map(|s| s.id).collect();
    assert_eq!(top, [inner]);
    assert_eq!(library(&h).len(), 4, "its books stay");
    assert_eq!(
        toast(&h),
        "Took “Outer” apart. Its books stay in the library."
    );
}

#[test]
fn a_long_trail_folds_its_middle_and_leads_back_up() {
    let mut h = reader(&[("books", "1"), ("library", "show")]);
    for n in 1..=5 {
        let id = new_shelf(&mut h, &format!("A shelf with a long name, level {n}"));
        shelve(&mut h, ShelfAction::GoTo(Some(id)));
    }
    h.run();
    let trail = h.state().library_state().trail();
    assert_eq!(trail.len(), 6, "Home and five levels");
    assert!(h.query_by_label("Show the 1 levels above").is_none());
    let fold = h.get_by_label_contains("levels above");
    let open = format!("{} shelf options", trail[5].name);
    assert!(h.query_by_label(&open).is_some(), "the open level shows");
    fold.click();
    h.run();
    let second = trail[1].id;
    h.get_by_label(&format!("Go back to {}", trail[1].name))
        .click();
    h.run();
    assert_eq!(open_shelf(&h), second);
    h.get_by_role_and_label(Role::Button, "Home").click();
    h.run();
    assert_eq!(open_shelf(&h), None);
}

#[test]
fn a_removed_open_shelf_gives_way_to_its_parent() {
    let mut h = reader(&[("books", "2"), ("library", "show")]);
    let outer = new_shelf(&mut h, "Outer");
    shelve(&mut h, ShelfAction::GoTo(Some(outer)));
    shelve(&mut h, ShelfAction::New);
    let inner = open_shelf(&h).unwrap();
    shelve(&mut h, ShelfAction::Apart(inner));
    assert_eq!(open_shelf(&h), Some(outer));
    assert_eq!(h.state().library_state().renaming(), None);
}

#[test]
fn ctrl_click_starts_a_selection_that_plain_clicks_then_extend() {
    let mut h = reader(&[("books", "6"), ("library", "show")]);
    let (one, two) = (title_of(&h, 1), title_of(&h, 2));
    h.get_by_label(&one)
        .click_modifiers(egui::Modifiers::COMMAND);
    h.run();
    assert_eq!(picks(&h), [book_id(&h, 1)]);
    assert!(h.query_by_label("1 selected").is_some(), "the bar shows");
    h.get_by_label(&two).click();
    h.run();
    assert_eq!(picks(&h).len(), 2);
    assert!(h.state().library_showing(), "nothing opened");
    h.get_by_label(&two).click();
    h.run();
    assert_eq!(picks(&h), [book_id(&h, 1)]);
    h.key_press(egui::Key::Escape);
    h.run();
    assert!(picks(&h).is_empty());
    assert!(h.state().library_showing());
}

#[test]
fn shift_click_picks_the_run_between_and_ctrl_a_picks_all() {
    let mut h = reader(&[("books", "6"), ("library", "show"), ("layout", "list")]);
    let mut titles: Vec<String> = library(&h).books().map(|b| b.title.value.clone()).collect();
    titles.sort_by(|a, b| top(&h, a).total_cmp(&top(&h, b)));
    h.get_by_label(&titles[1])
        .click_modifiers(egui::Modifiers::COMMAND);
    h.run();
    h.get_by_label(&titles[4])
        .click_modifiers(egui::Modifiers::SHIFT);
    h.run();
    assert_eq!(picks(&h).len(), 4, "{titles:?}");
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run();
    assert_eq!(picks(&h).len(), 6);
    h.get_by_label("Done").click();
    h.run();
    assert!(picks(&h).is_empty());
}

#[test]
fn picks_go_on_a_new_shelf_together_and_come_off_it() {
    let mut h = reader(&[("books", "5"), ("library", "show")]);
    let (a, b) = (book_id(&h, 1), book_id(&h, 2));
    let both = vec![Pick::Book(a), Pick::Book(b)];
    act(&mut h, Action::Pick(PickAction::Only(both)));
    h.get_by_label("Add to shelf").click();
    h.run();
    h.get_by_label("New shelf").click();
    h.run();
    assert_eq!(open_shelf(&h), None, "the page stays where it was");
    let shelf = library(&h).children(None)[0].id;
    assert_eq!(library(&h).shelf_books(shelf).len(), 2);
    assert!(picks(&h).is_empty());
    shelve(&mut h, ShelfAction::GoTo(Some(shelf)));
    act(&mut h, Action::Pick(PickAction::Only(vec![Pick::Book(a)])));
    shelve(&mut h, file(&[a], Some(shelf), None, false));
    assert_eq!(library(&h).shelf_books(shelf).len(), 1);
    assert!(toast(&h).starts_with("Took “"), "{}", toast(&h));
}

#[test]
fn the_bar_adds_picks_to_a_shelf_they_may_go_on() {
    let mut h = reader(&[("books", "4"), ("library", "show")]);
    let poetry = new_shelf(&mut h, "Poetry");
    let prose = new_shelf(&mut h, "Prose");
    let a = book_id(&h, 1);
    let picked = vec![Pick::Book(a), Pick::Shelf(poetry)];
    act(&mut h, Action::Pick(PickAction::Only(picked)));
    assert!(shows(&h, "2 selected"));
    h.get_by_label("Add to shelf").click();
    h.run();
    assert_eq!(h.query_all_by_label("Poetry").count(), 1);
    let rows = h.get_all_by_label("Prose");
    let row = rows.max_by(|x, y| x.rect().top().total_cmp(&y.rect().top()));
    row.expect("offered").click();
    h.run();
    assert!(library(&h).shelf_books(prose).iter().any(|b| b.id == a));
    let lib = library(&h);
    assert_eq!(
        lib.shelf(poetry).and_then(|s| lib.parent_of(s)),
        Some(prose)
    );
    assert!(
        !h.state().library_state().picks().active(),
        "done selecting"
    );
}

#[test]
fn a_dragged_selection_moves_onto_a_shelf_together() {
    let mut h = reader(&[("books", "5"), ("library", "show")]);
    let shelf = new_shelf(&mut h, "Poetry");
    let (one, two) = (title_of(&h, 1), title_of(&h, 2));
    h.get_by_label(&one)
        .click_modifiers(egui::Modifiers::COMMAND);
    h.run();
    h.get_by_label(&two)
        .click_modifiers(egui::Modifiers::COMMAND);
    h.run();
    let from = h.get_by_label(&one).rect().center();
    let target = h.get_by_label("Poetry").rect().center();
    carry(&mut h, from, target);
    release(&mut h, target);
    assert_eq!(library(&h).shelf_books(shelf).len(), 2, "{}", toast(&h));
    assert_eq!(toast(&h), "Added 2 books to “Poetry”.");
    assert!(picks(&h).is_empty(), "a drop lets go");
}

#[test]
fn a_card_menu_offers_what_a_book_can_do() {
    let mut h = reader(&[("books", "4"), ("library", "show")]);
    let title = title_of(&h, 1);
    h.get_by_label(&title).click_secondary();
    h.run();
    let entries = [
        "Open",
        "Open in split",
        "Select",
        "Rename…",
        "Duplicate",
        "Read separately",
        "Remove from library",
    ];
    for entry in entries {
        assert!(h.query_by_label(entry).is_some(), "{entry}");
    }
    h.get_by_label("Rename…").click();
    h.run();
    assert!(name_field(&h).is_focused());
    name_field(&h).type_text("Moby Dick");
    h.run();
    h.key_press(egui::Key::Enter);
    h.run();
    let renamed = library(&h).book(book_id(&h, 1)).unwrap();
    assert_eq!(renamed.title.value, "Moby Dick");
    assert!(h.state().library_state().sheet().is_none());
}

#[test]
fn a_shelf_menu_offers_to_back_up_its_books() {
    let mut h = reader(&[("books", "4"), ("library", "show")]);
    let shelf = new_shelf(&mut h, "Poetry");
    let id = book_id(&h, 1);
    shelve(&mut h, file(&[id], None, Some(shelf), true));
    h.run();
    h.get_by_label("Poetry").click_secondary();
    h.run();
    assert!(h.query_by_label("Back up…").is_some());
    h.get_by_label("Back up…").click();
    h.run();
    assert!(h.query_by_label("Back up…").is_none(), "the menu closes");
}

#[test]
fn the_picks_menu_offers_to_back_the_selection_up() {
    let mut h = reader(&[("books", "4"), ("library", "show")]);
    let (one, two) = (title_of(&h, 1), title_of(&h, 2));
    h.get_by_label(&one)
        .click_modifiers(egui::Modifiers::COMMAND);
    h.run();
    h.get_by_label(&two).click();
    h.run();
    assert_eq!(picks(&h).len(), 2);
    h.get_by_label(&two).click_secondary();
    h.run();
    assert!(h.query_by_label("Back up (2)").is_some());
    h.get_by_label("Back up (2)").click();
    h.run();
    assert!(picks(&h).is_empty(), "selecting ends");
    assert!(h.query_by_label("Back up (2)").is_none(), "the menu closes");
}
