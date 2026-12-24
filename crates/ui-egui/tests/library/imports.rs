//! Subfolder shelving, conflict prompts, links, and list rows.

use egui_kittest::kittest::Queryable as _;

use super::*;

#[test]
fn a_folder_is_shelved_through_its_own_subfolders() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Books");
    put(&root, "top.md", &note("Top Note"));
    put(&root, "Poe/raven.md", &note("Raven Note"));
    put(&root, "Poe/Early/early.md", &note("Early Note"));
    put(&root, "Woolf/waves.md", &note("Waves Note"));
    let mut h = kept_in(dir.path());
    act(&mut h, read_in(&root));
    assert_eq!(library(&h).len(), 4, "{}", state(&h));
    let books = library(&h).children(None)[0].id;
    assert_eq!(library(&h).shelf(books).unwrap().name.value, "Books");
    shelve(&mut h, ShelfAction::GoTo(Some(books)));
    assert!(shows(&h, "Top Note"));
    assert!(
        shows(&h, "Poe") && shows(&h, "Woolf"),
        "a shelf per subfolder"
    );
    assert!(!shows(&h, "Raven Note"), "below, so not here");
    let poe = library(&h).children(Some(books));
    let poe = poe.iter().find(|s| s.name.value == "Poe").unwrap().id;
    shelve(&mut h, ShelfAction::GoTo(Some(poe)));
    assert!(shows(&h, "Raven Note"));
    assert!(shows(&h, "Early"));
    assert!(!shows(&h, "Top Note"));
    shelve(&mut h, ShelfAction::GoTo(None));
    act(&mut h, Action::Search(SearchAction::Text("early".into())));
    assert!(shows(&h, "Early Note"));
}

#[test]
fn the_plus_card_ends_the_page_but_not_a_search() {
    let mut h = reader(&[("books", "3"), ("library", "show")]);
    h.get_by_label("Add books").click();
    h.run();
    for entry in ["Choose files…", "Choose a folder…", "New shelf"] {
        assert!(h.query_by_label(entry).is_some(), "{entry}");
    }
    assert!(h.query_by_label("Add files in place…").is_none());
    h.key_press(egui::Key::Escape);
    h.run();
    let text = mareader_engine::library::SearchAction::Text("b".into());
    act(&mut h, Action::Search(text));
    assert!(h.query_by_label("Add books").is_none());
}

/// The page's own menu reaches the file pickers with the plus card out of view.
#[test]
fn the_page_menu_offers_add_new_books() {
    let mut h = reader(&[("books", "3"), ("library", "show")]);
    let page = egui::pos2(450.0, 620.0);
    press(&mut h, page, egui::PointerButton::Secondary);
    assert!(h.query_by_label("Add new books").is_some(), "{}", state(&h));
    h.get_by_label("Add new books").hover();
    h.run_steps(20);
    for entry in ["Choose files…", "Choose a folder…", "Online Library"] {
        assert!(h.query_by_label(entry).is_some(), "{entry}");
    }
    h.get_by_label("New shelf").click();
    h.run();
    assert!(open_shelf(&h).is_some(), "{}", state(&h));
}

/// The submenu's Online Library row opens the sheet.
#[test]
fn the_page_menu_opens_the_online_library() {
    let mut h = reader(&[("books", "3"), ("library", "show")]);
    press(
        &mut h,
        egui::pos2(450.0, 620.0),
        egui::PointerButton::Secondary,
    );
    h.get_by_label("Add new books").hover();
    h.run_steps(20);
    h.get_by_label("Online Library").click();
    h.run_steps(16);
    h.get_by_label("+ Add Catalog");
}

/// Shapes drawn inside `rect`, as text, for frame-to-frame compares.
fn shapes_in(h: &Harness<'static, MareaderApp>, rect: egui::Rect) -> Vec<String> {
    fn walk(shape: &egui::Shape, rect: egui::Rect, out: &mut Vec<String>) {
        match shape {
            egui::Shape::Vec(children) => {
                for child in children {
                    walk(child, rect, out);
                }
            }
            egui::Shape::Noop | egui::Shape::Callback(_) => {}
            other if other.visual_bounding_rect().intersects(rect) => {
                out.push(format!("{other:?}"));
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for clipped in &h.output().shapes {
        if clipped.clip_rect.intersects(rect) {
            walk(&clipped.shape, rect, &mut out);
        }
    }
    out
}

/// The search bar's plus answers a click, never a hover.
#[test]
fn the_search_bar_plus_animates_on_click_not_hover() {
    let mut h = reader(&[("books", "3"), ("library", "show")]);
    until(&mut h, |h| h.query_by_label("Add books…").is_some());
    let area = h.get_by_label("Add books…").rect();
    h.hover_at(area.center());
    h.step();
    let first = shapes_in(&h, area);
    assert!(!first.is_empty(), "the plus drew shapes");
    h.run_steps(4);
    let later = shapes_in(&h, area);
    assert_eq!(first, later, "hover alone must not animate the plus");
}

/// The submenu rests beside the menu's own card, never over its edge.
#[test]
fn a_submenu_rests_beside_the_menu_never_on_it() {
    let mut h = reader(&[("books", "3"), ("library", "show")]);
    press(
        &mut h,
        egui::pos2(450.0, 620.0),
        egui::PointerButton::Secondary,
    );
    h.get_by_label("Add new books").hover();
    h.run_steps(20);
    let row = h.get_by_label("Add new books").rect();
    let sub = h.get_by_label("Choose files…").rect();
    // Both rows sit inside their cards, so the cards clear each other too.
    assert!(sub.left() >= row.right() + 12.0, "{sub:?} beside {row:?}");
    assert!(
        (sub.top() - row.top()).abs() <= 8.0,
        "level with its row: {sub:?} {row:?}"
    );
    assert!(sub.right() <= 900.0, "inside the window: {sub:?}");
}

/// A right-click opens the page's menu from the page's edges too.
#[test]
fn the_page_menu_opens_at_the_pages_edges() {
    let mut h = reader(&[("books", "3"), ("library", "show")]);
    let points = [
        ("left", egui::pos2(6.0, 300.0)),
        ("right", egui::pos2(894.0, 300.0)),
        ("top", egui::pos2(450.0, 60.0)),
        ("bottom", egui::pos2(450.0, 694.0)),
    ];
    for (side, pos) in points {
        press(&mut h, pos, egui::PointerButton::Secondary);
        assert!(
            h.query_by_label("Add new books").is_some(),
            "{side} edge: {}",
            state(&h)
        );
        h.key_press(egui::Key::Escape);
        h.run();
    }
}

/// The plus beside the search field opens the very menu the card does.
#[test]
fn the_search_bar_plus_opens_the_add_menu() {
    let mut h = reader(&[("books", "3"), ("library", "show")]);
    until(&mut h, |h| h.query_by_label("Add books…").is_some());
    h.get_by_label("Add books…").click();
    until(&mut h, |h| h.query_by_label("New shelf").is_some());
    for entry in ["Choose files…", "Choose a folder…", "New shelf"] {
        assert!(h.query_by_label(entry).is_some(), "{entry}");
    }
}

#[test]
fn a_book_read_in_place_asks_before_it_leaves_its_folder() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Books");
    put(&root, "top.md", &note("Top Note"));
    let raven = put(&root, "Poe/raven.md", &note("Raven Note"));
    let mut h = kept_in(dir.path());
    act(&mut h, read_in(&root));
    let books = library(&h).children(None)[0].id;
    let poe = library(&h).children(Some(books))[0].id;
    let id = library(&h).book_at(&raven).unwrap();
    shelve(&mut h, file(&[id], Some(poe), None, false));
    assert!(shows(&h, "Copying books read in place"));
    assert!(shows(&h, "1 book from “Books”"), "{}", state(&h));
    h.get_by_label("Cancel").click();
    h.run();
    assert!(h.state().library_state().sheet().is_none());
    assert!(library(&h).shelves_of(id).contains(&poe), "left as it was");
    shelve(&mut h, file(&[id], Some(poe), None, false));
    h.get_by_label("Copy and move").click();
    h.run();
    h.run();
    let book = library(&h).book(id).unwrap();
    assert_eq!(book.locations[0].origin, Origin::Store, "{}", toast(&h));
    assert!(library(&h).shelves_of(id).is_empty(), "{}", toast(&h));
    assert!(raven.is_file(), "the folder on disk is untouched");
    let top = library(&h).book_at(&root.join("top.md").canonicalize().unwrap());
    shelve(&mut h, ShelfAction::Apart(books));
    assert!(shows(&h, "Take shelf apart"));
    assert!(
        library(&h).shelf(books).is_some(),
        "nothing before the answer"
    );
    assert!(top.is_some());
}

#[test]
fn a_move_onto_a_shelf_holding_the_name_asks_first() {
    let mut h = reader(&[("books", "4"), ("library", "show")]);
    let (a, b) = (new_shelf(&mut h, "A"), new_shelf(&mut h, "B"));
    let (kept, moving) = (book_id(&h, 0), book_id(&h, 1));
    let name = title_of(&h, 0);
    act(&mut h, Action::Rename(Named::Book(moving), name.clone()));
    shelve(&mut h, file(&[kept], None, Some(a), false));
    shelve(&mut h, file(&[moving], None, Some(b), false));
    shelve(&mut h, file(&[moving], Some(b), Some(a), false));
    assert!(h.state().library_state().questions().next().is_some());
    assert_eq!(library(&h).shelf_books(a).len(), 1, "nothing lands yet");
    h.get_by_label("As new").click();
    h.run();
    assert!(h.state().library_state().questions().next().is_none());
    assert_eq!(library(&h).shelf_books(a).len(), 2);
    assert!(library(&h).shelf_books(b).is_empty(), "moved, not added");
    let fresh = &library(&h).book(moving).unwrap().title.value;
    assert_ne!(fresh, &name, "kept apart by a new name");
}

#[test]
fn a_questions_cancel_sits_close_under_its_choices() {
    let mut h = reader(&[("books", "4"), ("library", "show")]);
    let (a, b) = (new_shelf(&mut h, "A"), new_shelf(&mut h, "B"));
    let (kept, moving) = (book_id(&h, 0), book_id(&h, 1));
    let name = title_of(&h, 0);
    act(&mut h, Action::Rename(Named::Book(moving), name.clone()));
    shelve(&mut h, file(&[kept], None, Some(a), false));
    shelve(&mut h, file(&[moving], None, Some(b), false));
    shelve(&mut h, file(&[moving], Some(b), Some(a), false));
    h.run();
    let under = h.get_by_label("As new").rect().bottom();
    let cancel = h.get_by_label("Cancel").rect().top();
    assert!(cancel - under < 120.0, "the footer hugs the choices");
}

#[test]
fn a_link_lights_what_it_points_at_and_goes_without_it() {
    let mut h = reader(&[("books", "2"), ("library", "show")]);
    let dune = book_id(&h, 0);
    let kept = new_shelf(&mut h, "Kept");
    shelve(&mut h, file(&[dune], None, Some(kept), false));
    shelve(&mut h, ShelfAction::GoTo(None));
    let link = make_link(&mut h, LinkTo::Book(dune), "Pointer");
    h.get_by_label("Pointer").click();
    h.run();
    let lit = h.state().library_state().revealed();
    assert_eq!(
        lit,
        Some(Pick::Book(dune)),
        "it lights the book, never opens it"
    );
    assert_eq!(open_shelf(&h), Some(kept), "where the book is");
    shelve(&mut h, ShelfAction::GoTo(None));
    let links = vec![link];
    shelve(
        &mut h,
        ShelfAction::Carry(Move {
            links: links.clone(),
            to: Some(kept),
            ..Move::default()
        }),
    );
    assert_eq!(toast(&h), "Moved “Pointer” to “Kept”.");
    assert_eq!(library(&h).link(link).unwrap().level.value, Some(kept));
    book(
        &mut h,
        BookAction::AskRemove {
            books: Vec::new(),
            shelves: Vec::new(),
            links,
        },
    );
    let says = "The book it points to stays.";
    assert!(
        h.query_by_label(says).is_some(),
        "the alert says what stays"
    );
    assert!(h.query_by_label("Remove the link “Pointer”?").is_some());
    h.get_by_label("Remove").click();
    h.run();
    assert!(library(&h).link(link).is_none());
    assert!(library(&h).book(dune).is_some(), "the book stays");
    assert_eq!(toast(&h), "Removed the link “Pointer”.");
}

#[test]
fn removing_a_shelf_asks_in_a_short_alert_and_keeps_its_books() {
    let mut h = reader(&[("books", "2"), ("library", "show")]);
    let dune = book_id(&h, 0);
    let kept = new_shelf(&mut h, "Kept");
    shelve(&mut h, file(&[dune], None, Some(kept), false));
    shelve(&mut h, ShelfAction::GoTo(None));
    let shelves = vec![kept];
    book(
        &mut h,
        BookAction::AskRemove {
            books: Vec::new(),
            shelves,
            links: Vec::new(),
        },
    );
    assert!(h.query_by_label("Remove the shelf “Kept”?").is_some());
    let off = "Off, its books stay in the library.";
    assert!(
        h.query_by_label(off).is_some(),
        "the switch says what stays"
    );
    let inside = "Remove everything inside";
    h.get_by_role_and_label(Role::CheckBox, inside).click();
    h.run();
    let on = "1 book goes too.";
    assert!(h.query_by_label(on).is_some(), "on, it says what goes");
    h.get_by_role_and_label(Role::CheckBox, inside).click();
    h.run();
    // Let the alert's glide come to rest before its button is pressed.
    h.run_steps(30);
    h.get_by_label("Remove").click();
    h.run();
    assert!(library(&h).shelf(kept).is_none());
    assert!(library(&h).book(dune).is_some(), "its books stay");
    assert_eq!(toast(&h), "Removed “Kept”.");
}

#[test]
fn duplicating_a_book_makes_the_librarys_own_copy_under_the_next_name() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Shelf");
    let raven = put(&root, "raven.epub", &raven_bytes());
    let mut h = kept_in(dir.path());
    act(&mut h, read_in(root.clone()));
    let id = library(&h).book_at(&raven).unwrap();
    let title = library(&h).book(id).unwrap().title.value.clone();
    book(&mut h, BookAction::Duplicate(vec![Pick::Book(id)]));
    h.run();
    assert_eq!(toast(&h), format!("Duplicated as “{title}_1”."));
    let copy = library(&h).books().find(|b| b.id != id).unwrap();
    let home = copy.home().unwrap();
    assert_eq!(home.origin, Origin::Store, "the library's own");
    assert!(raven.is_file() && home.path != raven);
}

#[test]
fn a_folders_shelf_menu_watches_its_own_subfolder() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Shelf");
    put(&root, "raven.epub", &raven_bytes());
    put(&root, "sub/notes.md", NOTES);
    let mut h = reader(&[("library", "show")]);
    act(&mut h, read_in(root.clone()));
    let named = |h: &Harness<'static, MareaderApp>, name: &str| {
        let mut all = library(h).shelves();
        all.find(|s| s.name.value == name).map(|s| s.id).unwrap()
    };
    let (top, sub) = (named(&h, "Shelf"), named(&h, "sub"));
    shelve(&mut h, ShelfAction::GoTo(Some(top)));
    let on = library(&h).shelf_tracked(sub);
    h.get_by_label("sub").click_secondary();
    h.run();
    let label = match on {
        true => "Stop watching this subfolder",
        false => "Watch this subfolder for new books",
    };
    assert!(
        h.query_by_label("Only “sub” and the folders inside it")
            .is_some()
    );
    assert!(h.query_by_label("Duplicate").is_some());
    h.get_by_label(label).click();
    h.run();
    h.run();
    let said = match on {
        true => "“sub” in Shelf is no longer watched for new books.",
        false => "Watching “sub” in Shelf for new books.",
    };
    assert_eq!(toast(&h), said);
    assert_eq!(library(&h).shelf_tracked(sub), !on);
    shelve(&mut h, ShelfAction::Watch(sub, true));
    shelve(&mut h, ShelfAction::GoTo(Some(sub)));
    // The toast above must not swallow the menu button's click.
    h.state_mut().queue(Sent::Ui(UiCommand::ClearToasts));
    h.run_steps(30);
    h.get_by_label("sub shelf options").click();
    h.run();
    assert!(shows(&h, WATCHED_NOTE), "a watched folder's shelf says so");
}

#[test]
fn a_shelf_row_in_the_list_unfolds_in_place_and_its_button_opens_it() {
    let options = [
        ("books", "8"),
        ("shelves", "demo"),
        ("home", "unshelved"),
        ("layout", "list"),
        ("library", "show"),
    ];
    let mut h = reader(&options);
    let named = |h: &Harness<'static, MareaderApp>, name: &str| {
        let mut all = library(h).shelves();
        all.find(|s| s.name.value == name).map(|s| s.id).unwrap()
    };
    let (fiction, classics) = (named(&h, "Fiction"), named(&h, "Classics"));
    let model = library(&h);
    let only = (model.shelf_books(fiction).into_iter())
        .find(|b| !model.shelves_of(b.id).contains(&classics))
        .map(|b| b.title.value.clone())
        .unwrap();
    assert!(h.query_by_label("Classics").is_none(), "folded");
    h.get_by_label("Fiction").click();
    h.run();
    assert!(h.query_by_label("Classics").is_some(), "its shelves show");
    assert!(h.query_by_label(&only).is_some(), "and its books");
    assert_eq!(open_shelf(&h), None, "the page stays where it is");
    h.get_by_label("Fiction").click();
    h.run();
    assert!(h.query_by_label("Classics").is_none(), "it folds again");
    h.get_by_label("Open the Fiction shelf").click();
    h.run();
    assert_eq!(open_shelf(&h), Some(fiction));
}

#[test]
fn empty_space_context_menu_stays_compact() {
    let mut h = reader(&[("books", "3"), ("library", "show")]);
    let pos = egui::pos2(450.0, 620.0);
    h.hover_at(pos);
    h.run_steps(1);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        h.run_steps(1);
    }
    h.run_steps(3);
    let row = h.get_by_label("New shelf").rect();
    assert!(
        row.width() <= 240.0,
        "menu row stretched across the page: {row:?}"
    );
}
