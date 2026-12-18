//! Navigation, headless: the outline, thumbnails and the page bar.

use egui::accesskit::{Role, Toggled};
use egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use mareader_engine::command::Command;
use mareader_engine::pane::ViewMode;
use mareader_ui_egui::MareaderApp;
use mareader_ui_egui::ui_command::Sent;

use crate::common::go_to as go;

type H = Harness<'static, MareaderApp>;

fn reader(options: &[(&str, &str)]) -> H {
    let mut app = MareaderApp::default();
    app.set_option("workers", "0").ok();
    app.set_option("pdf", "sample:40").ok();
    for (k, v) in options {
        app.set_option(k, v).ok();
    }
    let mut h = Harness::builder()
        .allow_missing_glyphs()
        .with_size(egui::vec2(1000.0, 700.0))
        .with_step_dt(1.0 / 60.0)
        .with_max_steps(200)
        .build_eframe(|_| app);
    h.run_steps(3);
    h.run();
    h
}

fn current(h: &H) -> usize {
    let pane = h.state().active_pane();
    h.state().documents().current(pane).unwrap_or(usize::MAX)
}

/// Brings the bar up by pointing at the pane's bottom edge.
fn raise_bar(h: &mut H) {
    h.hover_at(egui::pos2(600.0, 697.0));
    h.run();
}

fn selected(h: &H, label: &str) -> Option<bool> {
    h.query_by_label(label)
        .map(|n| n.accesskit_node().toggled() == Some(Toggled::True))
}

#[test]
fn clicking_a_chapter_jumps_there_and_marks_it() {
    let mut h = reader(&[("sidebar", "outline")]);
    assert_eq!(selected(&h, "Chapter 1: Opening"), Some(true));
    h.get_by_label("Chapter 3: Reading").click();
    h.run();
    assert_eq!(current(&h), 10);
    assert_eq!(selected(&h, "Chapter 3: Reading"), Some(true));
    assert_eq!(selected(&h, "Chapter 1: Opening"), Some(false));
    // Reading on marks the deepest entry holding the page.
    go(&mut h, 12);
    assert_eq!(selected(&h, "3.1 Scrolling"), Some(true));
}

fn book(options: &[(&str, &str)]) -> H {
    let mut app = MareaderApp::default();
    app.set_option("workers", "0").ok();
    for (k, v) in options {
        app.set_option(k, v).ok();
    }
    let mut h = Harness::builder()
        .allow_missing_glyphs()
        .with_size(egui::vec2(1000.0, 700.0))
        .with_step_dt(1.0 / 60.0)
        .with_max_steps(200)
        .build_eframe(|_| app);
    h.run_steps(3);
    h.run();
    h
}

fn outline_page(h: &H, title: &str) -> Option<usize> {
    let pane = h.state().active_pane();
    let reading = h.state().documents().reading(pane)?;
    let entry = reading.document.outline().iter().find(|e| e.title == title);
    entry.map(|e| e.page)
}

#[test]
fn a_book_s_contents_jump_to_its_parts_and_follow_the_page() {
    let mut h = book(&[
        ("epub", "sample:3"),
        ("sidebar", "outline"),
        ("view", "single"),
        ("animations", "false"),
    ]);
    let chapter = outline_page(&h, "Chapter 1");
    let part = outline_page(&h, "Part 1.2");
    assert!(chapter.is_some() && chapter < part, "{chapter:?} {part:?}");
    h.get_by_label("Part 1.2").click();
    h.run();
    assert_eq!(Some(current(&h)), part);
    assert_eq!(selected(&h, "Part 1.2"), Some(true));
    // Reading back marks the chapter again.
    go(&mut h, chapter.unwrap_or_default());
    assert_eq!(selected(&h, "Chapter 1"), Some(true));
    assert_eq!(selected(&h, "Part 1.2"), Some(false));
}

#[test]
fn the_thumbnails_follow_the_page_and_a_click_jumps() {
    let mut h = reader(&[("sidebar", "thumbnails")]);
    assert_eq!(selected(&h, "Page 1"), Some(true));
    // Far pages aren't drawn until the reader gets near them.
    assert!(h.query_by_label("Page 31").is_none());
    go(&mut h, 30);
    h.run_steps(30);
    assert_eq!(selected(&h, "Page 31"), Some(true));
    assert!(h.query_by_label("Page 1").is_none());
    h.get_by_label("Page 32").click();
    h.run();
    assert_eq!(current(&h), 31);
}

#[test]
fn the_page_entry_jumps_and_snaps_back_from_nonsense() {
    let mut h = reader(&[]);
    raise_bar(&mut h);
    let enter = |h: &mut H, text: &str| {
        h.get_by_role(Role::TextInput).click();
        h.run();
        h.key_press_modifiers(Modifiers::COMMAND, Key::A);
        h.get_by_role(Role::TextInput).type_text(text);
        h.key_press(Key::Enter);
        h.run();
    };
    enter(&mut h, "12");
    assert_eq!(current(&h), 11);
    enter(&mut h, "page");
    assert_eq!(current(&h), 11);
    // Past the end lands on the last page.
    enter(&mut h, "400");
    assert_eq!(current(&h), 39);
    assert_eq!(
        h.get_by_role(Role::TextInput)
            .accesskit_node()
            .value()
            .as_deref(),
        Some("40")
    );
}

#[test]
fn the_bar_turns_by_spreads_and_hides_when_left() {
    let mut h = reader(&[]);
    h.state_mut()
        .queue(Sent::Engine(Command::View(ViewMode::Spread)));
    h.run();
    raise_bar(&mut h);
    h.get_by_label("Next page").click();
    h.run();
    assert_eq!(current(&h), 2);
    h.get_by_label("Previous page").click();
    h.run();
    assert_eq!(current(&h), 0);
    h.hover_at(egui::pos2(600.0, 300.0));
    h.run_steps(60);
    assert!(h.query_by_label("Next page").is_none());
}

#[test]
fn a_short_page_jumped_to_in_a_stream_stays_the_page_read() {
    // Its front matter breaks often: pages far shorter than the pane.
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../epub/tests/books");
    let raven = dir.join("the-raven-gutenberg-17192.epub");
    let mut h = book(&[("epub", raven.to_str().unwrap_or_default())]);
    h.state_mut()
        .queue(Sent::Engine(Command::View(ViewMode::Vertical)));
    h.run();
    for page in 1..6 {
        go(&mut h, page);
        h.run_steps(3);
        assert_eq!(current(&h), page);
    }
    // Moving the strip hands the page back to the one under its centre.
    h.hover_at(egui::pos2(600.0, 350.0));
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -3000.0),
        modifiers: Modifiers::NONE,
        source: egui::MouseWheelSource::Wheel,
        phase: egui::TouchPhase::Move,
    });
    h.run();
    h.run_steps(3);
    assert!(current(&h) > 5, "{}", current(&h));
}

fn set_mode(h: &mut H, mode: ViewMode) {
    h.state_mut().queue(Sent::Engine(Command::View(mode)));
    h.run_steps(3);
    h.run();
}

#[test]
fn spread_mode_highlights_both_thumbnails_of_the_open_spread() {
    let mut h = book(&[
        ("pdf", "sample:5"),
        ("sidebar", "thumbnails"),
        ("animations", "false"),
    ]);
    set_mode(&mut h, ViewMode::Spread);
    assert_eq!(selected(&h, "Page 1"), Some(true));
    assert_eq!(selected(&h, "Page 2"), Some(true));
    assert_eq!(selected(&h, "Page 3"), Some(false));
    h.get_by_label("Page 4").click();
    h.run();
    assert_eq!(selected(&h, "Page 1"), Some(false));
    assert_eq!(selected(&h, "Page 2"), Some(false));
    assert_eq!(selected(&h, "Page 3"), Some(true));
    assert_eq!(selected(&h, "Page 4"), Some(true));
    assert_eq!(selected(&h, "Page 5"), Some(false));
    // An odd last page stands alone.
    go(&mut h, 4);
    assert_eq!(selected(&h, "Page 4"), Some(false));
    assert_eq!(selected(&h, "Page 5"), Some(true));
    // Single-page mode goes back to marking only the current page.
    go(&mut h, 2);
    set_mode(&mut h, ViewMode::Single);
    assert_eq!(selected(&h, "Page 3"), Some(true));
    assert_eq!(selected(&h, "Page 4"), Some(false));
}

#[test]
fn spread_mode_keeps_a_cover_page_alone_and_pairs_the_rest() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../epub/tests/books");
    let fxl = dir.join("fxl.epub");
    let mut h = book(&[
        ("epub", fxl.to_str().unwrap_or_default()),
        ("sidebar", "thumbnails"),
        ("animations", "false"),
    ]);
    set_mode(&mut h, ViewMode::Spread);
    // Cover sits alone on the far side; the first spread pairs on the next row.
    assert_eq!(selected(&h, "Page 1"), Some(true));
    assert_eq!(selected(&h, "Page 2"), Some(false));
    assert_eq!(selected(&h, "Page 3"), Some(false));
    let (p1, p2, p3) = (
        h.get_by_label("Page 1").rect(),
        h.get_by_label("Page 2").rect(),
        h.get_by_label("Page 3").rect(),
    );
    assert!(p1.left() > p2.left() && p1.bottom() < p2.top());
    assert!((p2.top() - p3.top()).abs() < 1.0 && p2.left() < p3.left());
    h.get_by_label("Page 2").click();
    h.run();
    assert_eq!(selected(&h, "Page 1"), Some(false));
    assert_eq!(selected(&h, "Page 2"), Some(true));
    assert_eq!(selected(&h, "Page 3"), Some(true));
    assert_eq!(selected(&h, "Page 4"), Some(false));
    // Clicking the other page of the same spread keeps both highlighted.
    h.get_by_label("Page 3").click();
    h.run();
    assert_eq!(selected(&h, "Page 2"), Some(true));
    assert_eq!(selected(&h, "Page 3"), Some(true));
    go(&mut h, 3);
    assert_eq!(selected(&h, "Page 2"), Some(false));
    assert_eq!(selected(&h, "Page 3"), Some(false));
    assert_eq!(selected(&h, "Page 4"), Some(true));
    assert_eq!(selected(&h, "Page 5"), Some(true));
}

#[test]
fn shortcuts_mouse_and_titlebar_step_through_route_and_shelf_history() {
    use mareader_engine::library::{Action, ShelfAction};
    use mareader_engine::route::Route;
    use mareader_engine::space::Room;
    use mareader_ui_egui::ui_command::UiCommand;

    let mut h = book(&[
        ("pdf", "sample:6"),
        ("books", "4"),
        ("shelves", "demo"),
        ("platform", "mac"),
        ("pinned", "true"),
        ("animations", "false"),
    ]);
    assert_eq!(h.state().route(), Route::Reader);
    assert!(h.get_by_label("Back").accesskit_node().is_disabled());
    assert!(h.get_by_label("Forward").accesskit_node().is_disabled());

    h.state_mut().queue(Sent::Ui(UiCommand::ShowLibrary));
    h.run();
    assert_eq!(h.state().route(), Route::Library);
    assert!(!h.get_by_label("Back").accesskit_node().is_disabled());

    let fiction = h
        .state()
        .library()
        .shelves()
        .find(|s| s.name.value == "Fiction")
        .expect("Fiction shelf")
        .id;
    h.state_mut()
        .queue(Sent::Engine(Command::Library(Action::Shelf(
            ShelfAction::GoTo(Some(fiction)),
        ))));
    h.run();
    assert_eq!(h.state().library_state().at(), Some(fiction));

    h.state_mut()
        .queue(Sent::Engine(Command::ShowSpace(Room::Hub)));
    h.run();
    assert_eq!(h.state().route(), Route::Space);
    assert_eq!(h.state().session().room(), Room::Hub);

    h.key_press_modifiers(Modifiers::COMMAND, Key::OpenBracket);
    h.run();
    assert_eq!(h.state().route(), Route::Library);
    assert_eq!(h.state().library_state().at(), Some(fiction));
    assert!(!h.get_by_label("Forward").accesskit_node().is_disabled());

    h.key_press_modifiers(Modifiers::COMMAND, Key::ArrowLeft);
    h.run();
    assert_eq!(h.state().route(), Route::Library);
    assert_eq!(h.state().library_state().at(), None);

    h.key_press_modifiers(Modifiers::COMMAND, Key::CloseBracket);
    h.run();
    assert_eq!(h.state().library_state().at(), Some(fiction));

    let away = egui::pos2(500.0, 350.0);
    for (button, expected_route) in [
        (egui::PointerButton::Extra1, Route::Library),
        (egui::PointerButton::Extra2, Route::Library),
    ] {
        h.event(egui::Event::PointerButton {
            pos: away,
            button,
            pressed: true,
            modifiers: Modifiers::NONE,
        });
        h.event(egui::Event::PointerButton {
            pos: away,
            button,
            pressed: false,
            modifiers: Modifiers::NONE,
        });
        h.run();
        assert_eq!(h.state().route(), expected_route);
    }
    assert_eq!(h.state().library_state().at(), Some(fiction));

    h.get_by_label("Back").click();
    h.run();
    assert_eq!(h.state().library_state().at(), None);
    h.get_by_label("Back").click();
    h.run();
    assert_eq!(h.state().route(), Route::Reader);
}

#[test]
fn multipane_reader_resets_on_library_book_click_and_restores_on_back() {
    use mareader_engine::route::Route;
    use mareader_ui_egui::ui_command::UiCommand;
    use mareader_workspace::SplitAxis;

    let dir = tempfile::tempdir().expect("tempdir");
    let raw_a = dir.path().join("first.pdf");
    let raw_b = dir.path().join("second.pdf");
    let raw_c = dir.path().join("third.pdf");
    std::fs::write(&raw_a, mareader_pdf::sample::pdf(6, "First Split")).expect("pdf a");
    std::fs::write(&raw_b, mareader_pdf::sample::pdf(4, "Second Split")).expect("pdf b");
    std::fs::write(&raw_c, mareader_pdf::sample::pdf(5, "Third Library Book")).expect("pdf c");
    let path_a = raw_a.canonicalize().expect("canon a");
    let path_b = raw_b.canonicalize().expect("canon b");
    let path_c = raw_c.canonicalize().expect("canon c");

    let mut h = book(&[
        ("pdf", path_a.to_str().expect("utf8")),
        ("pinned", "true"),
        ("animations", "false"),
    ]);
    let open_c = mareader_engine::documents::OpenRequest::path(path_c.clone());
    h.state_mut().queue(Sent::Engine(Command::Open(open_c)));
    h.run();
    let chosen = h
        .state()
        .library()
        .book_at(&path_c)
        .expect("recorded third book");

    let open_a = mareader_engine::documents::OpenRequest::path(path_a);
    h.state_mut().queue(Sent::Engine(Command::Open(open_a)));
    h.run();
    h.state_mut()
        .queue(Sent::Engine(Command::Split(SplitAxis::Horizontal)));
    h.run();
    let open_b = mareader_engine::documents::OpenRequest::path(path_b);
    h.state_mut().queue(Sent::Engine(Command::Open(open_b)));
    h.run();
    assert_eq!(h.state().panes().len(), 2);

    h.state_mut().queue(Sent::Ui(UiCommand::ShowLibrary));
    h.run();
    assert_eq!(h.state().route(), Route::Library);

    h.state_mut().queue(Sent::Engine(Command::OpenBook(chosen)));
    h.run();
    assert_eq!(h.state().route(), Route::Reader);
    assert_eq!(h.state().panes().len(), 1);
    assert_eq!(
        h.state().session().book_in(h.state().active_pane()),
        Some(chosen)
    );

    h.get_by_label("Back").click();
    h.run();
    assert_eq!(h.state().route(), Route::Library);

    h.get_by_label("Back").click();
    h.run();
    assert_eq!(h.state().route(), Route::Reader);
    assert_eq!(h.state().panes().len(), 2);
}

#[test]
fn library_pins_recent_sessions_with_configurable_cap_and_empty_search_suggestions() {
    use mareader_engine::documents::Placement;
    use mareader_engine::route::Route;
    use mareader_ui_egui::ui_command::UiCommand;
    use mareader_workspace::SplitAxis;

    let dir = tempfile::tempdir().expect("tempdir");
    let raw_a = dir.path().join("alpha.pdf");
    let raw_b = dir.path().join("beta.pdf");
    let raw_c = dir.path().join("gamma.pdf");
    std::fs::write(&raw_a, mareader_pdf::sample::pdf(5, "Alpha Study")).expect("pdf a");
    std::fs::write(&raw_b, mareader_pdf::sample::pdf(4, "Beta Reference")).expect("pdf b");
    std::fs::write(&raw_c, mareader_pdf::sample::pdf(6, "Gamma Notes")).expect("pdf c");
    let path_a = raw_a.canonicalize().expect("canon a");
    let path_b = raw_b.canonicalize().expect("canon b");
    let path_c = raw_c.canonicalize().expect("canon c");

    let mut h = book(&[
        ("pdf", path_a.to_str().expect("utf8")),
        ("pinned", "true"),
        ("animations", "false"),
    ]);
    h.run();

    // Open Beta in split for a 2-pane session, then Gamma alone.
    h.state_mut()
        .queue(Sent::Engine(Command::Split(SplitAxis::Horizontal)));
    h.run();
    let open_b = mareader_engine::documents::OpenRequest::path(path_b.clone());
    h.state_mut().queue(Sent::Engine(Command::Open(open_b)));
    h.run();
    assert_eq!(h.state().panes().len(), 2);

    h.state_mut().queue(Sent::Ui(UiCommand::ShowLibrary));
    h.run();

    // Open Gamma as a single-pane session from Library.
    let open_c = mareader_engine::documents::OpenRequest::path(path_c.clone());
    h.state_mut().queue(Sent::Engine(Command::Open(open_c)));
    h.run();
    assert_eq!(h.state().panes().len(), 1);

    h.state_mut().queue(Sent::Ui(UiCommand::ShowLibrary));
    h.run();
    assert_eq!(h.state().route(), Route::Library);

    // Pinned recent session cards show at the front of Library.
    let single_label = "Recent session: Gamma Notes";
    let multi_label = "Recent session: Alpha Study · Beta Reference";
    assert!(h.query_by_label(single_label).is_some());
    assert!(h.query_by_label(multi_label).is_some());

    // Empty-query search focus immediately opens recent book suggestions.
    h.key_press_modifiers(Modifiers::COMMAND, Key::F);
    h.run();
    assert!(h.state().library_state().field().open);
    let sug_len = h
        .state()
        .session()
        .library()
        .search
        .suggestions
        .as_ref()
        .map(|(_, _, rows)| rows.len())
        .unwrap_or(0);
    assert!(sug_len > 0);
    h.key_press(Key::Escape);
    h.run();
    h.key_press(Key::Escape);
    h.run();

    // Clicking the multi-pane session card restores both Reader panes.
    h.get_by_label(multi_label).click();
    h.run();
    assert_eq!(h.state().route(), Route::Reader);
    assert_eq!(h.state().panes().len(), 2);

    // Explicit PlaceBook Beside from Library splits instead of resetting.
    h.state_mut().queue(Sent::Ui(UiCommand::ShowLibrary));
    h.run();
    let book_c = h.state().library().book_at(&path_c).expect("gamma id");
    h.state_mut().queue(Sent::Engine(Command::PlaceBook {
        book: book_c,
        pane: None,
        placement: Placement::Beside,
    }));
    h.run();
    assert_eq!(h.state().route(), Route::Reader);
    assert_eq!(h.state().panes().len(), 3);

    // Setting workspace.recent_sessions = 0 hides all pinned session cards.
    h.state_mut().queue(Sent::Ui(UiCommand::ShowLibrary));
    h.run();
    h.state_mut().queue(Sent::Engine(Command::SetField {
        path: "workspace.recent_sessions".into(),
        value: "0".into(),
    }));
    h.run();
    assert!(h.query_by_label(single_label).is_none());
    assert!(h.query_by_label(multi_label).is_none());

    // Re-enabling recent_sessions shows pinned rows in List view too.
    h.state_mut().queue(Sent::Engine(Command::SetField {
        path: "workspace.recent_sessions".into(),
        value: "3".into(),
    }));
    let mut list_view = h.state().settings().library;
    list_view.layout = mareader_library::Layout::List;
    h.state_mut()
        .queue(Sent::Engine(Command::SetLibraryView(list_view)));
    h.run();
    assert!(h.query_by_label(multi_label).is_some());

    // Library with pinned session rows draws zero frames at rest.
    h.hover_at(egui::pos2(600.0, 450.0));
    let mut settled = false;
    for _ in 0..180 {
        h.step();
        let out = h.output().viewport_output.get(&egui::ViewportId::ROOT);
        if out.is_some_and(|v| v.repaint_delay == std::time::Duration::MAX) {
            settled = true;
            break;
        }
    }
    assert!(settled, "Library with pinned recent sessions settles idle");
}
