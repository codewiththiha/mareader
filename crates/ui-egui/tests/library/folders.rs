//! Watched folders, moved files, and missing-book recovery.

use egui_kittest::kittest::Queryable as _;

use super::*;

#[test]
fn a_book_with_a_cover_shows_it_in_the_library() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("covered.epub");
    std::fs::write(&path, mareader_epub::sample::epub(2, "Covered")).unwrap();
    let mut h = reader(&[("epub", path.to_str().unwrap())]);
    assert_eq!(h.state().covers_shown(), 0, "none until the page shows");
    h.state_mut().queue(Sent::Ui(UiCommand::ShowLibrary));
    h.run();
    assert!(h.query_by_label("Covered").is_some(), "{}", state(&h));
    assert_eq!(h.state().covers_shown(), 1, "{}", state(&h));
    open(&mut h, "layout", "list");
    assert_eq!(h.state().covers_shown(), 1, "the list reuses it");
}

#[test]
fn the_library_keeps_its_own_title_bar_pin() {
    let mut h = reader(&[("pdf", "sample:5")]);
    let chrome = |h: &Harness<'static, MareaderApp>| {
        let c = &h.state().settings().chrome;
        (c.pinned(Bar::Reader), c.pinned(Bar::Library))
    };
    assert!(!h.state().pinned());
    h.state_mut().queue(Sent::Ui(UiCommand::ShowLibrary));
    h.run();
    assert!(h.state().pinned(), "the library pins by default");
    h.state_mut()
        .queue(Sent::Engine(Command::SetTitlebarPinned(false)));
    h.run();
    assert_eq!(chrome(&h), (false, false));
    h.state_mut().queue(Sent::Ui(UiCommand::ShowLibrary));
    h.run();
    assert!(!h.state().library_showing());
    h.state_mut()
        .queue(Sent::Engine(Command::SetTitlebarPinned(true)));
    h.run();
    assert_eq!(chrome(&h), (true, false), "the reader's pin alone");
    assert!(h.state().pinned());
}

#[test]
fn the_library_shows_no_rail_and_only_its_own_bar_tools() {
    let mut h = reader(&[("pdf", "sample:5"), ("sidebar", "outline")]);
    assert!(h.query_by_label("Collapse sidebar").is_some());
    h.state_mut().queue(Sent::Ui(UiCommand::ShowLibrary));
    h.run();
    let reader_only = [
        "Collapse sidebar",
        "Toggle sidebar",
        "Search",
        "View & tools",
    ];
    for gone in reader_only {
        assert!(h.query_by_label(gone).is_none(), "{gone} in the library");
    }
    for kept in ["Back", "Forward", "View options", "Appearance", "Settings"] {
        assert!(h.query_by_label(kept).is_some(), "{kept} missing");
    }
    assert!(!h.get_by_label("Back").accesskit_node().is_disabled());
    assert!(h.get_by_label("Forward").accesskit_node().is_disabled());
    assert!(h.state().sidebar().is_open(), "kept for the way back");
    h.get_by_label("Back").click();
    h.run();
    assert!(!h.state().library_showing());
    assert!(h.query_by_label("Collapse sidebar").is_some());
}

#[test]
fn the_library_settings_list_only_what_it_uses() {
    use mareader_engine::settings::Tab;
    let listed =
        |h: &Harness<'static, MareaderApp>, tab: &str| h.query_all_by_label(tab).count() > 0;
    let mut h = reader(&[("pdf", "sample:5")]);
    h.state_mut().queue(Sent::Ui(UiCommand::ShowLibrary));
    h.run();
    h.get_by_label("Settings").click();
    h.run();
    assert!(h.state().settings_window().is_open());
    assert_eq!(h.state().settings_window().tab(), Tab::ReadAloud);
    for kept in ["Read aloud", "Highlights", "Vocabulary", "AI models"] {
        assert!(listed(&h, kept), "{kept} missing");
    }
    for gone in ["Layout", "Panes", "Motion"] {
        assert!(!listed(&h, gone), "{gone} in the library");
    }
    h.state_mut().queue(Sent::Ui(UiCommand::CloseSettings));
    h.state_mut().queue(Sent::Ui(UiCommand::ShowLibrary));
    h.run();
    h.state_mut().queue(Sent::Ui(UiCommand::ShowSettings));
    h.run();
    for tab in ["Layout", "Panes", "Motion"] {
        assert!(listed(&h, tab), "{tab} missing in the reader");
    }
}

#[test]
fn an_empty_library_offers_no_way_back() {
    let mut app = MareaderApp::default();
    app.set_option("workers", "0").unwrap();
    app.set_option("pinned", "true").unwrap();
    let h = harness(app);
    assert!(h.get_by_label("Back").accesskit_node().is_disabled());
    assert!(h.get_by_label("Forward").accesskit_node().is_disabled());
    let h = reader(&[("library", "show")]);
    assert!(h.query_by_label("Back to reading").is_none());
    assert!(h.query_by_label("View options").is_some());
    assert!(h.get_by_label("Forward").accesskit_node().is_disabled());
}

#[test]
fn reader_commands_and_keys_do_nothing_in_the_library() {
    let mut h = reader(&[("pdf", "sample:5")]);
    h.state_mut().queue(Sent::Ui(UiCommand::ShowFind));
    h.run();
    assert!(h.state().find().is_open());
    h.state_mut().queue(Sent::Ui(UiCommand::ShowLibrary));
    h.run();
    assert!(
        !h.state().find().is_open(),
        "the find bar ends with the panes"
    );
    for c in [
        Sent::Engine(Command::Split(mareader_workspace::SplitAxis::Horizontal)),
        Sent::Ui(UiCommand::ToggleSidebar),
        Sent::Engine(Command::LastPage),
    ] {
        h.state_mut().queue(c);
    }
    h.key_press(egui::Key::End);
    h.run();
    assert!(h.state().library_showing());
    assert_eq!(h.state().panes().len(), 1);
    assert!(!h.state().sidebar().is_open());
    h.state_mut().queue(Sent::Ui(UiCommand::ShowLibrary));
    h.run();
    let app = h.state();
    let page = app.documents().current(app.active_pane());
    assert_eq!(page, Some(0), "no page turned behind the library");
}

#[test]
fn the_library_appearance_menu_has_no_page_texture() {
    let mut h = reader(&[
        ("pdf", "sample:5"),
        ("pinned", "true"),
        ("appearance_menu", "classic"),
    ]);
    h.get_by_label("Appearance").click();
    h.run();
    assert!(h.query_by_label("Page texture").is_some());
    h.key_press(egui::Key::Escape);
    h.run();
    h.state_mut().queue(Sent::Ui(UiCommand::ShowLibrary));
    h.run();
    h.get_by_label("Appearance").click();
    h.run();
    assert!(h.query_by_label("Mode & colour").is_some());
    assert!(
        h.query_by_label("Page texture").is_none(),
        "the shelf has no page"
    );
}

#[test]
fn the_view_menu_key_opens_the_librarys_own_menu() {
    let mut h = reader(&[("library", "show"), ("books", "3")]);
    h.state_mut().queue(Sent::Ui(UiCommand::ShowViewMenu));
    h.run();
    assert!(h.query_by_label("Sort by").is_some());
    assert!(
        h.query_by_label("Full screen").is_none(),
        "not the reader's"
    );
}

#[test]
fn library_show_after_an_open_lands_in_the_library() {
    let mut h = reader(&[("pdf", "sample:5"), ("library", "show")]);
    assert!(h.state().library_showing());
    assert!(!h.get_by_label("Back").accesskit_node().is_disabled());
    h.get_by_label("Back").click();
    h.run();
    assert!(!h.state().library_showing());
}

#[test]
fn a_folder_brings_in_its_books_where_they_are_and_says_how_many() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Books");
    put(&root, "raven.epub", &raven_bytes());
    put(&root, "notes/notes.md", NOTES);
    put(&root, "letter.docx", b"not a book");
    put(&root, ".trash/old.md", b"# Old");
    let mut h = reader(&[("library", "show")]);
    act(&mut h, read_in(root.clone()));
    assert_eq!(toast(&h), "Added 2 books from “Books”.", "{}", state(&h));
    let titles: Vec<String> = library(&h).books().map(|b| b.title.value.clone()).collect();
    assert!(titles.contains(&"Field Notes".to_owned()), "{titles:?}");
    assert!(titles.iter().any(|t| t.contains("Raven")), "{titles:?}");
    assert!(library(&h).books().all(|b| b.opened.value == 0));
    assert!(root.join("raven.epub").is_file());
    let top = library(&h).children(None);
    assert_eq!(top[0].name.value, "Books", "a shelf for the folder");
    act(&mut h, read_in(root.join("notes")));
    nothing_new(&mut h);
    assert_eq!(library(&h).len(), 2);
    assert_eq!(
        library(&h).folders().count(),
        1,
        "one tree, no second folder"
    );
}

#[test]
fn coming_back_to_the_window_finds_new_files_and_notices_gone_ones() {
    let dir = tempfile::tempdir().unwrap();
    let raven = put(dir.path(), "raven.epub", &raven_bytes());
    let mut h = reader(&[("library", "show")]);
    act(&mut h, read_in(dir.path()));
    let first = library(&h).book_at(&raven).unwrap();
    std::fs::remove_file(&raven).unwrap();
    let notes = put(dir.path(), "notes.md", NOTES);
    h.run_steps(150);
    h.input_mut().focused = false;
    h.run();
    h.input_mut().focused = true;
    h.run();
    h.run();
    assert!(library(&h).book_at(&notes).is_some(), "{}", state(&h));
    assert!(library(&h).book(first).unwrap().missing());
}

#[test]
fn a_file_moved_within_a_folder_keeps_its_book_and_place() {
    let dir = tempfile::tempdir().unwrap();
    let raven = put(dir.path(), "new/raven.epub", &raven_bytes());
    let mut h = reader(&[("library", "show")]);
    act(&mut h, read_in(dir.path()));
    let id = library(&h).book_at(&raven).unwrap();
    h.state_mut().queue(Sent::Engine(Command::OpenBook(id)));
    h.run();
    go_to(&mut h, 2);
    let now = moved(&raven, &dir.path().join("read/The Raven.epub"));
    act(&mut h, Action::Rescan);
    assert_eq!(library(&h).book_at(&now), Some(id), "{}", state(&h));
    assert_eq!(library(&h).len(), 1);
    assert_eq!(library(&h).position(id).map(|p| p.page), Some(2));
}

#[test]
fn a_lost_book_is_found_again_by_choosing_its_file() {
    let dir = tempfile::tempdir().unwrap();
    let raven = put(&dir.path().join("in"), "raven.epub", &raven_bytes());
    let mut h = reader(&[("library", "show")]);
    act(&mut h, read_in(dir.path().join("in")));
    let id = library(&h).book_at(&raven).unwrap();
    let elsewhere = moved(&raven, &dir.path().join("out/renamed.epub"));
    act(&mut h, Action::Rescan);
    assert!(library(&h).book(id).unwrap().missing());
    act(&mut h, Action::FindAgain(id));
    let path = elsewhere.clone();
    act(&mut h, Action::Relink { book: id, path });
    assert!(!library(&h).book(id).unwrap().missing(), "{}", state(&h));
    assert_eq!(library(&h).book_at(&elsewhere), Some(id));
    assert!(!h.state().library_showing(), "a found book opens");
}

#[test]
fn searching_a_folder_finds_a_lost_book_under_any_name() {
    let dir = tempfile::tempdir().unwrap();
    let raven = put(&dir.path().join("in"), "raven.epub", &raven_bytes());
    let mut h = reader(&[("library", "show")]);
    act(&mut h, read_in(dir.path().join("in")));
    let id = library(&h).book_at(&raven).unwrap();
    let deep = moved(&raven, &dir.path().join("attic/old/poems.epub"));
    act(&mut h, Action::Rescan);
    act(&mut h, Action::FindAgain(id));
    let folder = dir.path().join("attic");
    act(&mut h, Action::Seek { book: id, folder });
    assert_eq!(library(&h).book_at(&deep), Some(id), "{}", state(&h));
}

#[test]
fn a_namesake_with_other_content_is_offered_not_taken() {
    let dir = tempfile::tempdir().unwrap();
    let notes = put(&dir.path().join("in"), "notes.md", NOTES);
    let mut h = reader(&[("library", "show")]);
    act(&mut h, read_in(dir.path().join("in")));
    let id = library(&h).book_at(&notes).unwrap();
    let before = library(&h).book(id).unwrap().content;
    std::fs::remove_file(&notes).unwrap();
    let edited = put(
        &dir.path().join("backup"),
        "notes.md",
        b"# One\n\nText, revised.\n",
    );
    act(&mut h, Action::Rescan);
    act(&mut h, Action::FindAgain(id));
    let folder = dir.path().join("backup");
    act(&mut h, Action::Seek { book: id, folder });
    assert!(library(&h).book(id).unwrap().missing(), "asked first");
    h.get_by_label("Use this file").click();
    h.run();
    h.run();
    let book = library(&h).book(id).unwrap();
    assert!(!book.missing(), "{}", state(&h));
    assert_ne!(book.content, before);
    assert_eq!(library(&h).book_at(&edited), Some(id));
}

#[test]
fn importing_a_folder_again_brings_nothing_twice() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Shelf");
    let raven = put(&root, "raven.epub", &raven_bytes());
    put(&root, "notes.md", NOTES);
    let mut h = reader(&[("library", "show")]);
    act(&mut h, read_in(root.clone()));
    let id = library(&h).book_at(&raven).unwrap();
    act(&mut h, read_in(root));
    let shelf = nothing_new(&mut h);
    assert_eq!(shelf, library(&h).children(None)[0].id, "its own shelf");
    assert_eq!(library(&h).len(), 2);
    assert_eq!(library(&h).book_at(&raven), Some(id), "the same book");
    assert_eq!(library(&h).children(None).len(), 1, "one shelf");
}

#[test]
fn adding_a_folder_leaves_other_missing_books_missing() {
    let dir = tempfile::tempdir().unwrap();
    put(dir.path(), "notes.md", NOTES);
    let mut h = reader(&[("books", "4"), ("library", "show")]);
    let lost = library(&h).books().filter(|b| b.missing()).count();
    assert_eq!(lost, 1);
    act(&mut h, read_in(dir.path()));
    assert_eq!(library(&h).len(), 5, "{}", state(&h));
    assert_eq!(library(&h).books().filter(|b| b.missing()).count(), 1);
}

#[test]
fn an_empty_library_offers_to_add_a_folder() {
    let mut h = reader(&[("library", "show")]);
    h.get_by_label("Add books").click();
    h.run();
    assert!(h.query_by_label("Choose a folder…").is_some());
}

#[test]
fn a_new_shelf_opens_and_is_named_in_the_breadcrumb() {
    let mut h = reader(&[("books", "4"), ("library", "show")]);
    from_add_menu(&mut h, "New shelf");
    let id = open_shelf(&h).expect("the new shelf opens");
    assert_eq!(h.state().library_state().renaming(), None, "only opened");
    rename_from_crumb(&mut h, "New shelf");
    assert_eq!(h.state().library_state().renaming(), Some(id));
    let field = name_field(&h);
    assert!(field.is_focused());
    field.type_text("Poetry");
    h.run();
    h.key_press(egui::Key::Enter);
    h.run();
    let shelf = library(&h).shelf(id).unwrap();
    assert_eq!(shelf.name.value, "Poetry");
    assert_eq!(h.state().library_state().renaming(), None);
    assert!(h.state().library_showing());
    h.get_by_role_and_label(Role::Button, "Home").click();
    h.run();
    assert_eq!(open_shelf(&h), None);
    h.get_by_label("Poetry").click();
    h.run();
    assert_eq!(open_shelf(&h), Some(id));
}
