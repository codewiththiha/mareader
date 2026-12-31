//! Zoom, external file reload, and last-read session restore.

use egui_kittest::kittest::Queryable as _;

use super::*;

#[test]
fn the_fonts_tab_steps_the_size_and_switches_justification() {
    let mut h = reader(&[("epub", "sample:2")]);
    h.state_mut().set_option("settings", "fonts").ok();
    h.run_steps(3);
    assert_eq!(h.state().settings().text.font_size, 17.0);
    h.get_by_role_and_label(Role::Button, "More text size")
        .scroll_to_me();
    h.run();
    h.get_by_role_and_label(Role::Button, "More text size")
        .click();
    h.run_steps(2);
    assert_eq!(h.state().settings().text.size_pct(), 105.0);
    let own = "Override book font";
    h.get_by_role_and_label(Role::CheckBox, own).scroll_to_me();
    h.run();
    h.get_by_role_and_label(Role::CheckBox, own).click();
    h.run();
    assert!(h.state().settings().text.override_font);
    let justify = "Full justification";
    h.get_by_role_and_label(Role::CheckBox, justify)
        .scroll_to_me();
    h.run();
    h.get_by_role_and_label(Role::CheckBox, justify).click();
    h.run();
    assert!(h.state().settings().text.justify);
    let book = "Book layout";
    h.get_by_role_and_label(Role::CheckBox, book).scroll_to_me();
    h.run();
    h.get_by_role_and_label(Role::CheckBox, book).click();
    h.run();
    assert!(h.state().settings().text.book_layout);
    let families = "Book's own families";
    h.get_by_label(families).scroll_to_me();
    h.run();
    h.get_by_label(families).click();
    h.run();
    for slot in [
        "Body font",
        "Serif font",
        "Sans-serif font",
        "Monospace font",
    ] {
        // Each picker is a combo its row names, label and control alike.
        h.get_by_role_and_label(Role::ComboBox, slot);
    }
}

#[test]
fn open_beside_splits_and_opens_in_the_new_pane() {
    let mut h = reader(&[]);
    let first = h.state().active_pane();
    let request = OpenRequest {
        placement: Placement::Beside,
        ..sample(5)
    };
    h.state_mut().queue(Sent::Engine(Command::Open(request)));
    h.run();
    let panes = h.state().panes();
    assert_eq!(panes.len(), 2);
    let new = h.state().active_pane();
    assert_ne!(new, first);
    let docs = h.state().documents();
    assert_eq!(docs.page_count(new), Some(5));
    assert_eq!(docs.page_count(first), None, "the first pane stays empty");
}

#[test]
fn a_dropped_file_opens_in_the_pane_under_the_pointer() -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!("mareader-drop-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join("Dropped Notes.pdf");
    let pdf = mareader_pdf::sample::pdf(3, "untitled");
    std::fs::write(&path, pdf).map_err(|e| e.to_string())?;
    let mut h = reader(&[("panes", "2")]);
    let right = h.state().panes()[1];
    h.hover_at(egui::pos2(700.0, 350.0));
    h.run_steps(2);
    h.input_mut()
        .dropped_files
        .push(std::sync::Arc::new(Dropped(path)));
    h.run();
    assert_eq!(h.state().active_pane(), right);
    assert_eq!(h.state().title(), "Dropped Notes");
    std::fs::remove_dir_all(dir).map_err(|e| e.to_string())
}

#[test]
fn an_empty_pane_offers_adding_books() {
    let mut h = reader(&[]);
    h.get_by_label("Add books").click();
    h.run();
    for entry in ["Choose files…", "Choose a folder…", "New shelf"] {
        assert!(h.query_by_label(entry).is_some(), "{entry}");
    }
}

#[test]
fn zoom_keys_step_the_ladder_and_keep_the_page_in_view() {
    use mareader_engine::pane::Fit;
    use mareader_ui_egui::zoom::MAX;
    let mut h = reading_page_twenty();
    let before = zoom(&h);
    assert_eq!(before.fit, Some(Fit::Width));
    let page = current(&h);
    assert!(page > 5, "reading page {page}");
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Equals);
    h.run();
    let after = zoom(&h);
    assert_eq!(after.fit, None);
    assert_eq!(
        Some(after.zoom),
        mareader_ui_egui::zoom::next(before.zoom, mareader_engine::pane::Step::In)
    );
    assert_eq!(current(&h), page, "the page under the centre stays");
    h.key_press(egui::Key::Minus);
    h.run();
    assert!(zoom(&h).zoom < after.zoom);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Num0);
    h.run();
    assert_eq!(zoom(&h), before);
    assert_eq!(current(&h), page);
    for _ in 0..20 {
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Plus);
    }
    h.run();
    assert_eq!(zoom(&h).zoom, MAX);
    assert_eq!(current(&h), page);
}

#[test]
fn a_pinch_zooms_about_the_pointer() {
    let mut h = reading_page_twenty();
    let before = zoom(&h).zoom;
    let page = current(&h);
    h.hover_at(egui::pos2(450.0, 400.0));
    h.event(egui::Event::Zoom(1.5));
    h.run();
    let after = zoom(&h);
    assert_eq!(after.fit, None);
    assert!((after.zoom - before * 1.5).abs() < 1e-3, "{after:?}");
    assert_eq!(current(&h), page);
}

#[test]
fn the_menu_fits_the_page() {
    use mareader_engine::pane::Fit;
    let mut h = reader(&[("pdf", "sample:5")]);
    h.state_mut().queue(Sent::Ui(UiCommand::ShowViewMenu));
    h.run();
    h.get_by_label("Fit page").click();
    h.run();
    let z = zoom(&h);
    assert_eq!(z.fit, Some(Fit::Page));
    let want = (700.0 - 32.0) / 792.0;
    assert!((z.zoom - want).abs() < 0.01, "{z:?} want {want}");
    let _ = h.get_by_label(&z.percent());
}

#[test]
fn a_resize_refits_and_keeps_the_page() {
    let mut h = reading_page_twenty();
    let page = current(&h);
    h.set_size(egui::vec2(600.0, 700.0));
    h.run();
    let z = zoom(&h);
    assert!((z.zoom - 600.0 / 612.0).abs() < 0.01, "{z:?}");
    assert_eq!(current(&h), page);
}

#[test]
fn a_note_saved_elsewhere_reloads_where_it_is_read() -> Result<(), String> {
    let name = format!("mareader-live-{}.md", std::process::id());
    let file = File(std::env::temp_dir().join(name));
    std::fs::write(&file.0, "# Trip\n\nThe old words.\n").map_err(|e| e.to_string())?;
    let mut app = MareaderApp::default();
    app.queue(Sent::Engine(Command::Open(OpenRequest::path(
        file.0.clone(),
    ))));
    let mut h = launched(app);
    assert!(first_page(&h).contains("old words"), "{}", first_page(&h));
    let pane = h.state().active_pane();
    let before = h.state().documents().reading(pane).map(|r| r.doc);
    std::thread::sleep(std::time::Duration::from_millis(150));
    let saved = "# Trip\n\nThe new words, saved in another app.\n";
    std::fs::write(&file.0, saved).map_err(|e| e.to_string())?;
    settle(&mut h, |h| first_page(h).contains("new words"));
    assert!(first_page(&h).contains("new words"), "{}", first_page(&h));
    let after = h.state().documents().reading(pane).map(|r| r.doc);
    assert_ne!(before, after);
    assert_eq!(h.state().documents().stats().0, 1, "the old one closed");
    Ok(())
}

#[test]
fn a_pdf_saved_elsewhere_reloads_on_its_page_and_waits_out_a_bad_save() -> Result<(), String> {
    let file = File::sample(6, "live-pdf")?;
    let mut app = MareaderApp::default();
    app.queue(Sent::Engine(Command::Open(OpenRequest::path(
        file.0.clone(),
    ))));
    let mut h = launched(app);
    let pane = h.state().active_pane();
    h.state_mut()
        .queue(Sent::Engine(Command::GoTo { pane, page: 3 }));
    h.run_steps(30);
    assert_eq!(h.state().documents().current(pane), Some(3));
    let doc =
        |h: &Harness<'static, MareaderApp>| h.state().documents().reading(pane).map(|r| r.doc);
    let first = doc(&h);
    std::fs::write(&file.0, b"%PDF-1.7 half").map_err(|e| e.to_string())?;
    settle(&mut h, |_| false);
    assert_eq!(doc(&h), first, "the old one stays");
    assert_eq!(h.state().title(), "Read Last Time");
    let pdf = mareader_pdf::sample::pdf(6, "Saved Again");
    std::fs::write(&file.0, pdf).map_err(|e| e.to_string())?;
    settle(&mut h, |h| h.state().title() == "Saved Again");
    assert_eq!(h.state().title(), "Saved Again");
    assert_ne!(doc(&h), first);
    assert_eq!(h.state().documents().current(pane), Some(3), "on its page");
    Ok(())
}

#[test]
fn a_book_keeps_its_own_design_over_the_setting() -> Result<(), String> {
    use mareader_library::Design;
    use mareader_reflow::Design as Set;
    let file = File::book(2, "design")?;
    let mut app = MareaderApp::default();
    app.queue(Sent::Engine(Command::Open(OpenRequest::path(
        file.0.clone(),
    ))));
    let mut h = launched(app);
    let pane = h.state().active_pane();
    let design = |h: &Harness<'static, MareaderApp>| {
        h.state().documents().typography(pane).map(|t| t.design)
    };
    assert_eq!(design(&h), Some(Set::Auto));
    let Some((book, None)) = h.state().settings_scope().book_design else {
        return Err("the open book follows the setting".into());
    };
    h.state_mut().set_option("settings", "fonts").ok();
    h.run_steps(3);
    assert!(h.query_by_label("This book").is_some());
    let choose = mareader_engine::library::Action::Design(book, Some(Design::Off));
    h.state_mut().queue(Sent::Engine(Command::Library(choose)));
    h.run();
    let own = h.state().library().book(book).and_then(|b| b.design.value);
    assert_eq!(own, Some(Design::Off));
    assert_eq!(design(&h), Some(Set::Off));
    h.state_mut().set_option("design", "on").ok();
    h.run();
    assert_eq!(
        h.state().settings().text.book_design,
        mareader_settings::BookDesign::On
    );
    assert_eq!(design(&h), Some(Set::Off));
    let follow = mareader_engine::library::Action::Design(book, None);
    h.state_mut().queue(Sent::Engine(Command::Library(follow)));
    h.run();
    assert_eq!(design(&h), Some(Set::On));
    Ok(())
}

#[test]
fn the_book_read_at_exit_reopens_on_its_page() -> Result<(), String> {
    let file = File::sample(30, "resume")?;
    let dir = tempdir();
    let mut app = MareaderApp::kept(dir.path());
    let request = OpenRequest {
        page: 12,
        ..OpenRequest::path(file.0.clone())
    };
    app.queue(Sent::Engine(Command::Open(request)));
    let mut h = launched(app);
    h.state_mut().flush();
    let mut again = MareaderApp::kept(dir.path());
    assert!(again.resume(), "wrote {:?}", session_file(dir.path()));
    let h = launched(again);
    assert_eq!(h.state().title(), "Read Last Time");
    let pane = h.state().active_pane();
    assert_eq!(h.state().documents().current(pane), Some(12));
    drop(file);
    let mut moved = MareaderApp::kept(dir.path());
    assert!(!moved.resume());
    Ok(())
}

#[test]
fn a_book_read_at_exit_reopens_at_its_place_in_new_type() -> Result<(), String> {
    let file = File::book(6, "resume-book")?;
    let dir = tempdir();
    let mut app = MareaderApp::kept(dir.path());
    let request = OpenRequest {
        page: 8,
        ..OpenRequest::path(file.0.clone())
    };
    app.queue(Sent::Engine(Command::Open(request)));
    let mut h = launched(app);
    let pane = h.state().active_pane();
    assert_eq!(h.state().documents().current(pane), Some(8));
    let reading = h.state().documents().reading(pane);
    let place = reading.and_then(|r| r.document.anchor(8));
    assert!(place.is_some(), "a book's page has a place");
    h.state_mut().flush();
    let saved = session_file(dir.path())?;
    assert!(saved.contains("\"place\""), "{saved}");
    let mut again = MareaderApp::kept(dir.path());
    let mut settings = again.settings().clone();
    settings.text.font_size = 28.0;
    again.set_settings(settings);
    assert!(again.resume());
    let h = launched(again);
    let pane = h.state().active_pane();
    let current = h.state().documents().current(pane).unwrap_or(0);
    assert!(current > 8, "{current}");
    let book = h.state().documents().reading(pane).map(|r| r.document);
    let start = book.as_ref().and_then(|d| d.anchor(current));
    let next = book.as_ref().and_then(|d| d.anchor(current + 1));
    assert!(start.is_some() && start <= place, "{start:?} {place:?}");
    assert!(next.is_none() || next > place, "{next:?} {place:?}");
    Ok(())
}
