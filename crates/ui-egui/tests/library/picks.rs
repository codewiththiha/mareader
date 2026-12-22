//! Card context menus, separate reading positions, and copied imports.

use egui_kittest::kittest::Queryable as _;

use super::*;

#[test]
fn removing_a_folder_book_hides_it_until_restored_from_its_menu() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Shelf");
    let raven = put(&root, "raven.epub", &raven_bytes());
    put(&root, "notes.md", NOTES);
    let mut h = reader(&[("library", "show")]);
    act(&mut h, read_in(root.clone()));
    let id = library(&h).book_at(&raven).unwrap();
    let (books, shelves, links) = (vec![id], Vec::new(), Vec::new());
    book(
        &mut h,
        BookAction::AskRemove {
            books,
            shelves,
            links,
        },
    );
    let says = "The file stays on disk. Its folder won't add it back.";
    assert!(
        h.query_by_label(says).is_some(),
        "the alert says what stays"
    );
    let name = library(&h).book(id).unwrap().title.value.clone();
    let asks = format!("Remove “{name}”?");
    assert!(h.query_by_label(&asks).is_some(), "one book goes by name");
    h.get_by_label("Remove").click();
    h.run();
    assert!(library(&h).book(id).is_none());
    assert!(raven.is_file(), "the file is never touched");
    assert!(
        toast(&h).ends_with("The folder's Add menu can give them back."),
        "{}",
        toast(&h)
    );
    act(&mut h, Action::Rescan);
    assert!(
        library(&h).book_at(&raven).is_none(),
        "a rescan leaves it out"
    );
    h.run_steps(((mareader_engine::toast::UNDO_FOR + 1.0) * 60.0) as usize);
    assert_eq!(toast(&h), "");
    let shelf = library(&h).children(None)[0].id;
    shelve(&mut h, ShelfAction::GoTo(Some(shelf)));
    h.get_by_label("Add books").click();
    h.run();
    h.get_by_label("The Raven").click();
    h.run();
    h.run();
    let back = library(&h).book_at(&raven);
    let back = back.unwrap_or_else(|| panic!("not restored: {}", state(&h)));
    assert!(!library(&h).book(back).unwrap().missing());
    assert_eq!(library(&h).shelf_books(shelf).len(), 2, "back on its shelf");
    assert_eq!(toast(&h), "Restored “The Raven”.");
}

#[test]
fn erasing_a_position_restarts_an_open_book_before_it_returns() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Shelf");
    let path = put(&root, "raven.epub", &raven_bytes());
    let mut h = reader(&[("library", "show")]);
    act(&mut h, read_in(root.clone()));
    let id = library(&h).book_at(&path).unwrap();
    let content = library(&h).book(id).unwrap().content;
    let real = root.canonicalize().unwrap();
    let folder = library(&h).folder_at(&real, true).unwrap();

    h.state_mut().queue(Sent::Engine(Command::OpenBook(id)));
    h.run();
    h.run_steps(3);
    go_to(&mut h, 4);
    h.run_steps(3);
    assert_eq!(library(&h).position(id).map(|p| p.page), Some(4));
    h.state_mut().queue(Sent::Ui(UiCommand::ShowLibrary));
    h.run();

    book(
        &mut h,
        BookAction::AskRemove {
            books: vec![id],
            shelves: Vec::new(),
            links: Vec::new(),
        },
    );
    let erase = "Erase highlights, AI answers and reading position";
    assert!(h.query_by_role_and_label(Role::CheckBox, erase).is_some());
    h.get_by_role_and_label(Role::CheckBox, erase).click();
    h.run();
    h.get_by_label("Erase & remove").click();
    h.run_steps(5);

    assert!(library(&h).book(id).is_none());
    assert_eq!(
        library(&h).position(id).map(|p| (p.page, p.pages)),
        Some((0, 0))
    );
    let pane = h.state().active_pane();
    assert_eq!(h.state().documents().current(pane), Some(0));

    act(&mut h, Action::Restore { folder, content });
    assert_eq!(library(&h).book_at(&path), Some(id));
    assert_eq!(page(&h), 0, "the old open view cannot restore page 4");
    assert_ne!(library(&h).position(id).map(|p| p.page), Some(4));
}

#[test]
fn read_separately_keeps_a_second_place_in_the_same_file() {
    let path = raven();
    let mut h = reader(&[("epub", path.to_str().unwrap())]);
    go_to(&mut h, 2);
    h.run_steps(3);
    let id = library(&h).book_at(&path).unwrap();
    book(&mut h, BookAction::Twin(id));
    let twin = library(&h).books().find(|b| b.twin_of.value == Some(id));
    let twin = twin
        .map(|b| b.id)
        .unwrap_or_else(|| panic!("{}", state(&h)));
    assert_eq!(library(&h).book(twin).unwrap().title.value, "The Raven (2)");
    h.state_mut().queue(Sent::Engine(Command::OpenBook(twin)));
    h.run();
    h.run_steps(3);
    assert_eq!(page(&h), 0, "a twin starts at its own place");
    let last = h.state().last_document().map(|l| l.book);
    assert_eq!(last, Some(Some(twin)), "a relaunch reopens the twin");
    go_to(&mut h, 1);
    h.run_steps(3);
    assert_eq!(library(&h).position(twin).map(|p| p.page), Some(1));
    assert_eq!(library(&h).position(id).map(|p| p.page), Some(2));
    h.state_mut().queue(Sent::Engine(Command::OpenBook(id)));
    h.run();
    h.run_steps(3);
    assert_eq!(page(&h), 2, "the original kept its place");
}

#[test]
fn a_failed_open_leaves_the_next_open_as_the_files_own_book() {
    let dir = tempfile::tempdir().unwrap();
    let path = put(dir.path(), "raven.epub", &raven_bytes());
    let mut h = reader(&[("epub", path.to_str().unwrap())]);
    let (id, twin) = raven_and_twin(&mut h, &path);
    open(&mut h, "pdf", "sample:3");
    std::fs::write(&path, b"not a book").unwrap();
    h.state_mut().queue(Sent::Engine(Command::OpenBook(twin)));
    h.run();
    h.run_steps(3);
    assert!(toast(&h).starts_with("Couldn't open"), "{}", state(&h));
    std::fs::write(&path, raven_bytes()).unwrap();
    open(&mut h, "epub", path.to_str().unwrap());
    h.run_steps(3);
    let pane = h.state().active_pane();
    assert_eq!(
        h.state().documents().book(pane),
        None,
        "the file's own book"
    );
    assert_eq!(page(&h), 2, "at the original's place: {}", state(&h));
    go_to(&mut h, 3);
    h.run_steps(3);
    assert_eq!(library(&h).position(id).map(|p| p.page), Some(3));
    assert_ne!(library(&h).position(twin).map(|p| p.page), Some(3));
}

#[test]
fn a_twin_opened_beside_its_original_leaves_that_pane_alone() {
    let path = raven();
    let mut h = reader(&[("epub", path.to_str().unwrap())]);
    let first = h.state().active_pane();
    let (id, twin) = raven_and_twin(&mut h, &path);
    let split = Sent::Engine(Command::Split(mareader_workspace::SplitAxis::Horizontal));
    h.state_mut().queue(split);
    h.run();
    h.state_mut().queue(Sent::Engine(Command::OpenBook(twin)));
    h.run();
    h.run_steps(3);
    let beside = h.state().active_pane();
    assert_ne!(beside, first);
    assert_eq!(h.state().documents().book(beside), Some(twin));
    assert_eq!(
        h.state().documents().book(first),
        None,
        "still the original"
    );
    h.state_mut().queue(Sent::Engine(Command::FocusPane(first)));
    h.run();
    go_to(&mut h, 3);
    h.run_steps(3);
    assert_eq!(library(&h).position(id).map(|p| p.page), Some(3));
    assert_ne!(library(&h).position(twin).map(|p| p.page), Some(3));
}

#[test]
fn imports_are_copies_the_library_keeps_and_deletes_with_the_book() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("library");
    let outside = put(dir.path(), "Raven.epub", &raven_bytes());
    let mut app = MareaderApp::wired(Machine::library(root.clone()));
    app.set_option("workers", "0").ok();
    app.set_option("library", "show").ok();
    let mut h = harness(app);
    let shelf = new_shelf(&mut h, "Poems");
    let to = Some(shelf);
    book(
        &mut h,
        BookAction::Import {
            paths: vec![outside.clone()],
            to,
        },
    );
    assert_eq!(toast(&h), "Imported “The Raven” to “Poems”.");
    let b = library(&h).books().next().unwrap().clone();
    let copy = b.path().unwrap().to_path_buf();
    assert_eq!(b.locations[0].origin, Origin::Store);
    assert!(copy.starts_with(root.join("files").canonicalize().unwrap()));
    assert_eq!(library(&h).shelf_books(shelf).len(), 1);
    let notes = put(dir.path(), "notes.docx", b"not a book");
    book(
        &mut h,
        BookAction::Import {
            paths: vec![outside.clone(), notes],
            to: None,
        },
    );
    assert!(h.query_by_label("Already in your library").is_some());
    assert_eq!(library(&h).len(), 1);
    h.get_by_label("Show in library").click();
    h.run();
    assert!(h.state().library_state().questions().next().is_none());
    assert_eq!(library(&h).len(), 1, "going to it adds nothing");
    assert_eq!(open_shelf(&h), Some(shelf), "it shows where it is");
    let (books, shelves, links) = (vec![b.id], Vec::new(), Vec::new());
    book(
        &mut h,
        BookAction::AskRemove {
            books,
            shelves,
            links,
        },
    );
    let says = "The library's copy is deleted.";
    assert!(
        h.query_by_label(says).is_some(),
        "the alert says the copy goes"
    );
    h.get_by_label("Remove").click();
    h.run();
    h.run();
    assert!(!copy.exists(), "the library's copy goes");
    assert!(outside.is_file(), "the file imported from stays");
}

#[test]
fn the_duplicate_card_trims_its_copy_and_enter_shows_the_book() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("library");
    let outside = put(dir.path(), "Raven.epub", &raven_bytes());
    let mut app = MareaderApp::wired(Machine::library(root));
    app.set_option("workers", "0").ok();
    app.set_option("library", "show").ok();
    let mut h = harness(app);
    let shelf = new_shelf(&mut h, "Poems");
    book(
        &mut h,
        BookAction::Import {
            paths: vec![outside.clone()],
            to: Some(shelf),
        },
    );
    book(
        &mut h,
        BookAction::Import {
            paths: vec![outside],
            to: None,
        },
    );
    assert!(h.query_by_label("Already in your library").is_some());
    assert!(
        h.query_by_label("“The Raven” is already imported.")
            .is_some()
    );
    assert!(h.query_by_label("Import copy").is_some());
    assert!(h.query_by_label("Show in library").is_some());
    assert!(
        h.query_by_label("The library already holds this book")
            .is_none(),
        "the old filler is gone"
    );
    h.key_press(egui::Key::Enter);
    h.run();
    assert!(h.state().library_state().questions().next().is_none());
    assert_eq!(library(&h).len(), 1, "the safe answer adds nothing");
    assert_eq!(open_shelf(&h), Some(shelf), "it shows where the book is");
}

#[test]
fn a_folder_copied_in_takes_only_what_counts() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Shelf");
    put(&root, "raven.epub", &raven_bytes());
    put(&root, "deep/notes.md", NOTES);
    let empty = dir.path().join("Empty");
    std::fs::create_dir_all(&empty).unwrap();
    let mut h = kept_in(dir.path());
    act(&mut h, Action::AskFolder(root.clone()));
    assert!(h.query_by_label("Import a folder").is_some());
    h.get_by_label("Read books in place").click();
    h.run();
    h.get_by_label("MD").click();
    h.run();
    every_size(&mut h);
    h.get_by_label("Import").click();
    h.run();
    h.run();
    h.run();
    assert!(h.state().library_state().sheet().is_none());
    assert_eq!(library(&h).len(), 1, "{}", state(&h));
    let b = library(&h).books().next().unwrap();
    assert_eq!(b.locations[0].origin, Origin::Store);
    let folder = library(&h).folders().next().unwrap();
    assert!(folder.mode().copies(), "nothing is read in place");
    assert_eq!(toast(&h), "Added 1 book from “Shelf”.");
    let shelf = library(&h).children(None)[0].id;
    assert_eq!(library(&h).shelf(shelf).unwrap().name.value, "Shelf");
    assert_eq!(
        library(&h).shelf_books(shelf).len(),
        1,
        "a shelf per folder"
    );
    act(&mut h, Action::AskFolder(empty));
    h.get_by_label("Import").click();
    h.run();
    h.run();
    h.run();
    assert_eq!(toast(&h), "No books found in “Empty”.");
}

#[test]
fn a_folder_read_in_place_keeps_the_sheets_choices() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Shelf");
    put(&root, "raven.epub", &raven_bytes());
    put(&root, "notes.md", NOTES);
    let mut h = kept_in(dir.path());
    act(&mut h, Action::AskFolder(root.clone()));
    h.get_by_label("EPUB").click();
    h.run();
    every_size(&mut h);
    h.get_by_label("Import").click();
    h.run();
    h.run();
    let folder = library(&h).folders().next().unwrap().clone();
    assert!(!folder.opts.watch, "read in place, not watched");
    assert!(!folder.opts.formats.contains(&Format::Epub));
    assert_eq!(library(&h).len(), 1, "{}", state(&h));
    assert_eq!(title_of(&h, 0), "Field Notes");
    let shelf = library(&h).children(None)[0];
    assert_eq!(shelf.name.value, "Shelf", "a shelf for the folder");
    assert_eq!(library(&h).shelf_books(shelf.id).len(), 1);
    let last = h.state().library_state().last_options();
    assert!(!last.formats.contains(&Format::Epub), "kept for next time");
}

#[test]
fn covers_scrolled_past_never_pile_up_waiting() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Many");
    for n in 0..120 {
        let pdf = mareader_pdf::sample::pdf(1, &format!("Book {n}"));
        put(&root, &format!("b{n:03}.pdf"), &pdf);
    }
    let mut h = kept_in(dir.path());
    act(&mut h, read_in(&root));
    assert_eq!(library(&h).len(), 120, "{}", state(&h));
    h.hover_at(egui::pos2(450.0, 400.0));
    let mut most = 0;
    for _ in 0..80 {
        h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -300.0),
            modifiers: egui::Modifiers::NONE,
            source: egui::MouseWheelSource::Wheel,
            phase: egui::TouchPhase::Move,
        });
        h.step();
        let waiting = h.state().library_state().covers().waiting();
        most = most.max(waiting);
    }
    assert!(most <= 8, "{most} covers waited for a texture");
    assert!(h.state().covers_shown() > 0, "covers were drawn");
    assert!(h.state().library_state().covers().bytes() <= 64 << 20);
}

/// The alert's card is only ever as tall as the words in it.
#[test]
fn the_alert_shrinks_back_when_its_switch_goes_off_again() {
    fn span(h: &Harness<'static, MareaderApp>) -> f32 {
        let at = |label: &str| h.query_all_by_label(label).next().unwrap().rect();
        at("Cancel").top() - at("Remove the shelf “Kept”?").top()
    }
    let mut h = reader(&[("books", "2"), ("library", "show")]);
    let dune = book_id(&h, 0);
    h.state_mut().queue(Sent::Engine(Command::OpenBook(dune)));
    h.run();
    h.run_steps(3);
    go_to(&mut h, 4);
    h.run_steps(3);
    h.state_mut().queue(Sent::Ui(UiCommand::ShowLibrary));
    h.run();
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
    let open = span(&h);
    let inside = "Remove everything inside";
    h.get_by_role_and_label(Role::CheckBox, inside).click();
    h.run();
    let grown = span(&h);
    assert!(
        grown > open + 20.0,
        "the switch's row makes room: {open} to {grown}"
    );
    h.get_by_role_and_label(Role::CheckBox, inside).click();
    h.run();
    let back = span(&h);
    assert!(
        (back - open).abs() < 1.0,
        "and fits again once it is off: {open} to {back}"
    );
}
