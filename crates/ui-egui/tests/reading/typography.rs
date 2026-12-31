//! Book columns, appearance text dials, and per-pane typography.

use egui_kittest::kittest::{NodeT as _, Queryable as _};

use super::*;

#[test]
fn a_dropped_book_or_an_empty_window_leaves_nothing_to_reopen() -> Result<(), String> {
    let dir = tempdir();
    let mut h = reader_kept(dir.path(), &[]);
    h.state_mut().flush();
    assert_eq!(session_file(dir.path())?, "null");
    h.state_mut().queue(Sent::Engine(Command::Open(sample(3))));
    h.run();
    assert_eq!(h.state().last_document(), None);
    let mut app = MareaderApp::kept(dir.path());
    assert!(!app.resume());
    Ok(())
}

#[test]
fn one_file_in_two_panes_is_read_once_and_drawn_once() -> Result<(), String> {
    let file = File::sample(20, "twice")?;
    let mut h = reader(&[("panes", "2")]);
    let panes = h.state().panes();
    for pane in &panes {
        let request = OpenRequest {
            pane: Some(*pane),
            ..OpenRequest::path(file.0.clone())
        };
        h.state_mut().queue(Sent::Engine(Command::Open(request)));
        h.run();
    }
    let meter = h.state().documents().meter();
    assert_eq!(meter.documents, 1, "one parse");
    let shown = h.state().documents().visible(panes[0]).unwrap_or(0..0);
    assert_eq!(meter.pages, shown.len() + 1, "one set of pages");
    h.state_mut()
        .queue(Sent::Engine(Command::ClosePane(panes[1])));
    h.run();
    assert_eq!(h.state().documents().meter().documents, 1, "still read");
    Ok(())
}

#[test]
fn column_width_widens_a_book_s_pages_and_shows_only_for_books() {
    let mut h = reader(&[("epub", "sample:6")]);
    let pane = h.state().active_pane();
    let measure = |h: &Harness<'static, MareaderApp>| {
        let reading = h.state().documents().reading(pane);
        let width = reading
            .as_ref()
            .and_then(|r| r.document.page_sizes().first().map(|s| s.width));
        (
            width.unwrap_or(0.0),
            reading.map_or(0, |r| r.document.page_count()),
        )
    };
    let (width, pages) = measure(&h);
    h.state_mut().set_option("settings", "fonts").ok();
    h.run_steps(3);
    let slider = h.get_by_role_and_label(Role::Slider, "Column width");
    slider.scroll_to_me();
    h.run();
    h.state_mut().set_option("column_width", "140").ok();
    h.run();
    let (wider, fewer) = measure(&h);
    assert!(wider > width * 1.3, "{wider} vs {width}");
    assert!(fewer < pages, "{fewer} vs {pages}");
    let mut h = reader(&[("pdf", "sample:3")]);
    h.state_mut().set_option("settings", "fonts").ok();
    h.run_steps(3);
    assert!(h.query_by_label("Column width").is_none());
    assert!(h.query_by_label("Fonts").is_none());
}

#[test]
fn a_books_page_and_column_rows_follow_its_view() {
    let mut h = reader(&[("epub", "sample:2"), ("settings", "fonts")]);
    h.run_steps(3);
    assert!(shows(&h, "Column width") && !shows(&h, "Longest line"));
    let single = mareader_engine::pane::ViewMode::Single;
    h.state_mut().queue(Sent::Engine(Command::View(single)));
    h.run();
    assert!(shows(&h, "Longest line") && !shows(&h, "Column width"));
    let mut h = reader(&[("pdf", "sample:3"), ("settings", "fonts")]);
    h.run_steps(3);
    for label in ["Longest line", "Column width", "Override book font"] {
        assert!(!shows(&h, label), "{label}");
    }
}

fn split_epub(pdf_focused: bool) -> Harness<'static, MareaderApp> {
    let mut h = reader(&[
        ("panes", "2"),
        ("focus", "1"),
        ("pdf", "sample:3"),
        ("focus", "2"),
        ("epub", "sample:2"),
    ]);
    let focus = if pdf_focused { "1" } else { "2" };
    h.state_mut().set_option("focus", focus).ok();
    h.state_mut().set_option("settings", "theme").ok();
    h.run_steps(3);
    h
}

fn split_books() -> Harness<'static, MareaderApp> {
    let mut h = reader(&[
        ("panes", "2"),
        ("focus", "1"),
        ("epub", "sample:2"),
        ("focus", "2"),
        ("epub", "sample:3"),
    ]);
    h.state_mut().set_option("focus", "2").ok();
    h.state_mut().set_option("settings", "theme").ok();
    h.run_steps(3);
    h
}

fn assert_colours_stay_on_top(h: &Harness<'static, MareaderApp>) {
    let colours = h.get_by_label("Colours").rect();
    let paper = h.get_by_label("Paper").rect();
    let cutout = h.get_by_label("Cutout images").rect();
    assert!(colours.top() < paper.top(), "Colours stays above Paper");
    assert!(
        paper.top() < cutout.top(),
        "Paper stays above Cutout images"
    );
    assert_eq!(
        h.query_all_by_label("Open Appearance").count(),
        1,
        "shared colour controls are not duplicated"
    );
    assert_eq!(
        h.query_all_by_label("Appearance menu").count(),
        1,
        "shared menu controls are not duplicated"
    );
}

#[test]
fn colours_are_universal_without_a_single_pane_epub_switch() {
    let mut h = reader(&[
        ("epub", "sample:2"),
        ("settings", "theme"),
        ("pdf_mode", "recolour"),
    ]);
    h.run_steps(3);
    assert!(shows(&h, "Blend mode"));
    assert!(shows(&h, "Cutout images"));
    assert!(!shows(&h, "Show epub settings"));
    assert!(shows(&h, "Colours"));
    assert!(!shows(&h, "Colour"));
    assert!(shows(&h, "Text ink"));
    assert_colours_stay_on_top(&h);
    let mut h = reader(&[("pdf", "sample:3"), ("settings", "theme")]);
    h.run_steps(3);
    assert!(shows(&h, "Blend mode"));
    assert!(!shows(&h, "Show epub settings"));
    assert!(!shows(&h, "Book styles"));
}

#[test]
fn split_epub_settings_default_and_override_follow_focus() {
    let mut pdf = split_epub(true);
    pdf.state_mut().set_option("pdf_mode", "recolour").ok();
    pdf.run_steps(2);
    assert!(!pdf.state().settings_scope().book());
    assert!(pdf.state().settings_scope().epub.is_some());
    assert!(shows(&pdf, "Show epub settings"));
    assert!(shows(&pdf, "Blend mode"));
    assert!(!shows(&pdf, "Book styles"));
    pdf.get_by_role_and_label(Role::CheckBox, "Show epub settings")
        .click();
    pdf.run_steps(2);
    assert!(shows(&pdf, "Book styles"));
    assert!(shows(&pdf, "Column width"));
    assert!(!shows(&pdf, "Longest line"));
    assert_colours_stay_on_top(&pdf);

    let mut book = split_epub(false);
    book.state_mut().set_option("pdf_mode", "recolour").ok();
    book.run_steps(2);
    assert!(book.state().settings_scope().book());
    assert!(shows(&book, "Show epub settings"));
    assert!(shows(&book, "Book styles"));
    book.get_by_role_and_label(Role::CheckBox, "Show epub settings")
        .click();
    book.run_steps(2);
    assert!(!shows(&book, "Book styles"));
    book.get_by_role_and_label(Role::CheckBox, "Show epub settings")
        .click();
    book.run_steps(2);
    assert!(shows(&book, "Book styles"));
    assert_colours_stay_on_top(&book);
}

#[test]
fn split_books_keep_shared_colours_above_paper_when_epub_settings_are_shown() {
    let mut h = split_books();
    h.state_mut().set_option("pdf_mode", "recolour").ok();
    h.run_steps(2);
    assert!(h.state().settings_scope().book());
    let formats = h.state().open_formats();
    assert!(!formats.pdf && formats.epub);
    assert!(shows(&h, "Show epub settings"));
    assert!(shows(&h, "Book styles"));

    h.get_by_role_and_label(Role::CheckBox, "Show epub settings")
        .click();
    h.run_steps(2);
    assert!(!shows(&h, "Book styles"));
    h.get_by_role_and_label(Role::CheckBox, "Show epub settings")
        .click();
    h.run_steps(2);
    assert!(shows(&h, "Book styles"));
    assert_colours_stay_on_top(&h);
}

#[test]
fn paper_and_cutouts_precede_text_and_backdrop_follows() {
    let mut h = split_epub(false);
    h.state_mut().set_option("pdf_mode", "recolour").ok();
    h.run_steps(2);
    let paper = h.get_by_label("Paper").rect();
    let cutout = h.get_by_label("Cutout images").rect();
    let text = h.get_by_label("Book").rect();
    let backdrop = h.get_by_label("Backdrop").rect();
    assert!(paper.top() < cutout.top());
    assert!(cutout.top() < text.top());
    assert!(text.top() < backdrop.top());
}

#[test]
fn the_appearance_popover_offers_a_books_text_dials() {
    let switch = "Override book layout";
    let mut h = reader(&[("epub", "sample:2"), ("appearance_menu", "classic")]);
    h.state_mut().queue(Sent::Ui(UiCommand::ShowAppearance));
    h.run_steps(3);
    h.get_by_role_and_label(Role::CheckBox, switch)
        .scroll_to_me();
    h.run();
    h.get_by_role_and_label(Role::CheckBox, switch).click();
    h.run();
    assert!(h.state().settings().text.override_layout);
    let mut h = reader(&[("pdf", "sample:3")]);
    h.state_mut().queue(Sent::Ui(UiCommand::ShowAppearance));
    h.run_steps(3);
    assert!(!shows(&h, switch));
}

#[test]
fn layout_rows_follow_the_focused_document() {
    let mut h = reader(&[("pdf", "sample:3"), ("settings", "layout")]);
    h.run_steps(3);
    for label in [
        "No gap",
        "Scale my zoom with the pane",
        "Page shadow",
        "Page margin",
    ] {
        assert!(shows(&h, label), "a PDF has {label}");
    }
    let mut h = reader(&[("epub", "sample:2"), ("settings", "layout")]);
    h.run_steps(3);
    for label in ["No gap", "Scale my zoom with the pane", "Page shadow"] {
        assert!(!shows(&h, label), "a book's stream has no {label}");
    }
    assert!(shows(&h, "Page margin"));
    let single = mareader_engine::pane::ViewMode::Single;
    h.state_mut().queue(Sent::Engine(Command::View(single)));
    h.run();
    assert!(shows(&h, "No gap") && shows(&h, "Page shadow"));
    assert!(!shows(&h, "Scale my zoom with the pane"));
}

#[test]
fn pane_text_shows_only_while_split_with_a_book() {
    let label = "Independent text for each pane";
    let options = [("panes", "2"), ("focus", "2"), ("pdf", "sample:3")];
    let mut h = reader(&options);
    h.state_mut().set_option("settings", "panes").ok();
    h.run_steps(3);
    assert!(!shows(&h, label), "PDFs alone have no text settings");
    h.state_mut().set_option("focus", "1").ok();
    h.state_mut().set_option("epub", "sample:2").ok();
    h.run();
    h.state_mut().set_option("focus", "2").ok();
    h.run();
    assert!(!h.state().settings_scope().book());
    assert!(shows(&h, label));
    let mut h = reader(&[("epub", "sample:2"), ("settings", "panes")]);
    h.run_steps(3);
    assert!(!shows(&h, label), "one pane has nothing to keep apart");
}

#[test]
fn the_fonts_tab_switches_a_book_s_pictures_to_the_theme() {
    let mut h = reader(&[("epub", "sample:2")]);
    h.state_mut().set_option("settings", "fonts").ok();
    h.run_steps(3);
    let switch = "Theme pictures";
    h.get_by_role_and_label(Role::CheckBox, switch)
        .scroll_to_me();
    h.run();
    h.get_by_role_and_label(Role::CheckBox, switch).click();
    h.run_steps(2);
    assert!(h.state().settings().text.theme_pictures);
}

#[test]
fn the_fonts_tab_switches_a_book_s_emoji_to_the_theme() {
    let mut h = reader(&[("epub", "sample:2")]);
    h.state_mut().set_option("settings", "fonts").ok();
    h.run_steps(3);
    let switch = "Theme emoji";
    h.get_by_role_and_label(Role::CheckBox, switch)
        .scroll_to_me();
    h.run();
    assert!(!h.state().settings().text.theme_emojis);
    h.get_by_role_and_label(Role::CheckBox, switch).click();
    h.run_steps(2);
    assert!(h.state().settings().text.theme_emojis);
}

#[test]
fn a_book_offers_the_ink_dial_in_the_popover_and_the_fonts_tab() {
    let mut h = reader(&[("epub", "sample:2"), ("appearance_menu", "classic")]);
    open_appearance(&mut h);
    assert!(
        h.query_all_by_label("Text ink").next().is_some(),
        "the popover's dial"
    );
    h.key_press(egui::Key::Escape);
    h.run();
    h.state_mut().set_option("settings", "fonts").ok();
    h.run_steps(3);
    let less = "Less text ink";
    h.get_by_role_and_label(Role::Button, less).scroll_to_me();
    h.run();
    h.get_by_role_and_label(Role::Button, less).click();
    h.run_steps(2);
    assert_eq!(h.state().settings().text.ink_contrast, 95.0);
    let mut h = reader(&[
        ("pdf", "sample:3"),
        ("pdf_mode", "mode1"),
        ("appearance_menu", "classic"),
    ]);
    open_appearance(&mut h);
    assert!(h.query_all_by_label("Strength").next().is_some());
    assert!(h.query_all_by_label("Text ink").next().is_none());
    h.state_mut().set_option("pdf_mode", "mode2").ok();
    h.state_mut()
        .set_option("backdrop_readability", "shadow")
        .ok();
    h.run_steps(3);
    let ink = h.get_by_role_and_label(Role::Slider, "Text ink");
    assert!(!ink.accesskit_node().is_disabled(), "Mode 2 ink dial");
    h.state_mut()
        .set_option("backdrop_readability", "repaint")
        .ok();
    h.run_steps(3);
    assert!(
        h.query_all_by_label("Text ink").next().is_some(),
        "Repaint keeps the dial visible"
    );
    assert!(
        h.get_by_role_and_label(Role::Slider, "Text ink")
            .accesskit_node()
            .is_disabled(),
        "Repaint overrides ink"
    );
    h.key_press(egui::Key::Escape);
    h.run();
    h.state_mut().set_option("settings", "theme").ok();
    h.run_steps(3);
    let less = "Less text ink";
    h.get_by_role_and_label(Role::Button, less).scroll_to_me();
    h.run();
    assert!(
        h.get_by_role_and_label(Role::Button, less)
            .accesskit_node()
            .is_disabled(),
        "Settings ink under Repaint"
    );
    h.state_mut()
        .set_option("backdrop_readability", "shadow")
        .ok();
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, less).scroll_to_me();
    h.run();
    assert!(
        !h.get_by_role_and_label(Role::Button, less)
            .accesskit_node()
            .is_disabled(),
        "Settings ink under Shadow"
    );
    h.get_by_role_and_label(Role::Button, less).click();
    h.run_steps(2);
    assert_eq!(h.state().settings().text.ink_contrast, 95.0);
}

#[test]
fn a_press_on_a_pane_page_focuses_that_pane() {
    let mut h = reader(&[("panes", "2"), ("focus", "2"), ("pdf", "sample:5")]);
    h.state_mut().set_option("focus", "1").ok();
    h.state_mut().set_option("pdf", "sample:5").ok();
    h.run();
    let rects = h.state().pane_rects().to_vec();
    assert_eq!(rects.len(), 2, "{rects:?}");
    let (first, (second, right)) = (rects[0].0, rects[1]);
    assert_eq!(h.state().active_pane(), first);
    press(&mut h, right.center());
    assert_eq!(h.state().active_pane(), second);
}

#[test]
fn a_book_set_anew_keeps_the_line_read_on_top() {
    let mut h = reader(&[]);
    let pane = h.state().active_pane();
    let open = OpenRequest {
        pane: Some(pane),
        ..OpenRequest::path(raven())
    };
    h.state_mut().queue(Sent::Engine(Command::Open(open)));
    h.run();
    let book =
        |h: &Harness<'static, MareaderApp>| h.state().documents().reading(pane).expect("a book");
    h.hover_at(egui::pos2(450.0, 400.0));
    let mut before = None;
    for _ in 0..80 {
        h.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -170.0),
            modifiers: egui::Modifiers::NONE,
            source: egui::MouseWheelSource::Wheel,
            phase: egui::TouchPhase::Move,
        });
        h.run();
        let read = h.state().documents().place_read(pane);
        let page = read.and_then(|at| book(&h).document.locate(at));
        let start = page.and_then(|p| book(&h).document.anchor(p));
        if read.is_some() && start < read {
            before = read;
            break;
        }
    }
    let before = before.expect("a line mid-page");
    let was = book(&h).doc;
    h.state_mut().set_option("text_size", "28").ok();
    h.run();
    assert_ne!(book(&h).doc, was, "set anew");
    let now = book(&h).document.locate(before).expect("on a page");
    let shown = h.state().documents().visible(pane).unwrap_or(0..0);
    assert!(shown.contains(&now), "{now} in {shown:?}");
    assert_eq!(h.state().documents().place_read(pane), Some(before));
    h.state_mut().set_option("text_size", "17").ok();
    h.run();
    assert_eq!(
        h.state().documents().place_read(pane),
        Some(before),
        "and back"
    );
}

#[test]
fn independent_text_sets_each_pane_in_its_own_type() {
    let mut h = reader(&[("panes", "2"), ("independent_text", "true")]);
    let panes = h.state().panes();
    let (a, b) = (panes[0], panes[1]);
    for pane in [a, b] {
        let open = OpenRequest {
            pane: Some(pane),
            ..OpenRequest::path(raven())
        };
        h.state_mut().queue(Sent::Engine(Command::Open(open)));
        h.run();
    }
    let doc =
        |h: &Harness<'static, MareaderApp>, p| h.state().documents().reading(p).map(|r| r.doc);
    let pages = |h: &Harness<'static, MareaderApp>, p| h.state().documents().page_count(p);
    assert!(doc(&h, a).is_some());
    assert_eq!(doc(&h, a), doc(&h, b), "one file, one type: one parse");
    let (before, size) = (pages(&h, a), h.state().settings().text.font_size);
    h.state_mut().set_option("focus", "2").ok();
    h.state_mut().set_option("text_size", "28").ok();
    h.run();
    assert_ne!(doc(&h, a), doc(&h, b));
    assert_eq!(pages(&h, a), before);
    assert!(pages(&h, b) > before, "{:?} > {before:?}", pages(&h, b));
    assert_eq!(h.state().text(a).font_size, size);
    assert_eq!(h.state().text(b).font_size, 28.0);
    h.state_mut().set_option("column_width", "140").ok();
    h.run();
    assert_eq!(h.state().text(a).column_width_pct, 100.0);
    assert_eq!(h.state().text(b).column_width_pct, 140.0);
    h.state_mut().set_option("independent_text", "false").ok();
    h.run();
    assert_eq!(h.state().settings().text.font_size, 28.0);
    assert_eq!(doc(&h, a), doc(&h, b));
    assert_eq!(h.state().documents().stats().0, 1, "the other type closed");
}

#[test]
fn an_empty_pane_offers_the_books_read_lately() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../epub/tests/books");
    let raven = dir.join("the-raven-gutenberg-17192.epub");
    let raven = raven.canonicalize().unwrap_or(raven);
    let path = raven.to_str().unwrap_or_default();
    let mut h = reader(&[("epub", path), ("panes", "2")]);
    let title = h.state().library().recent()[0].title.value.clone();
    let reopen = format!("Reopen {title}");
    h.get_by_label(&reopen).click();
    h.run();
    assert!(h.query_by_label(&reopen).is_none(), "the pane took it");
    assert_eq!(h.state().panes().len(), 2);
}
