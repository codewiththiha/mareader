//! Notes panel, highlight restyling, chapter grouping, and bookmarks.

use egui_kittest::kittest::{NodeT as _, Queryable as _};

use super::*;

#[test]
fn the_ai_tab_picks_who_explains() {
    use mareader_engine::settings::Tab;
    use mareader_settings::Provider;
    let mut h = reader(&[("pdf", "sample")]);
    h.state_mut()
        .queue(Sent::Engine(Command::OpenSettings(Tab::Ai)));
    h.run();
    if h.query_by_label("Add a model").is_some() {
        h.get_by_label("Add a model").click();
    } else {
        h.state_mut()
            .queue(Sent::Engine(Command::OpenSettings(Tab::Models)));
    }
    h.run();
    if h.query_by_label("+  Add a model").is_some() {
        h.get_by_label("+  Add a model").click();
        h.run();
    }
    h.get_by_label("OpenAI").click();
    h.run();
    let ai = &h.state().settings().ai;
    let openai = ai.presets.iter().find(|p| p.provider == Provider::OpenAi);
    let id = openai.map(|p| p.id);
    assert!(id.is_some(), "{:?}", ai.presets);
    let explains = ai.tasks.choice(mareader_settings::TaskId::Explain) == id;
    let mac = cfg!(target_os = "macos");
    assert!(mac || explains, "the first model explains");
    let toggle = h.query_all_by_label("Use default address").next();
    assert!(toggle.is_some());
}

#[test]
fn several_marks_are_picked_and_removed_together() -> Out {
    let mut h = reader(&[("pdf", "sample:5")]);
    let pane = h.state().active_pane();
    for word in ["quick", "lazy"] {
        select(&mut h, 0, word);
        let (pen, color) = (Pen::Full, None);
        h.state_mut()
            .queue(Sent::Engine(Command::Highlight { pane, pen, color }));
        h.run();
    }
    assert_eq!(marks(&h).len(), 2);
    let (layer, sheet) = page(&h, 0)?;
    let quick = middle(&layer, sheet, find(&layer, "quick")? + 2)?;
    let lazy = middle(&layer, sheet, find(&layer, "lazy")? + 1)?;
    press(&mut h, quick, PointerButton::Secondary);
    h.get_by_label("Select several").click();
    h.run();
    assert!(h.state().study().picking());
    press(&mut h, lazy, PointerButton::Primary);
    h.get_by_label("2 selected");
    h.get_by_label("Remove (2)").click();
    h.run();
    assert!(marks(&h).is_empty());
    assert!(!h.state().study().picking());
    h.get_by_label("Undo").click();
    h.run();
    assert_eq!(marks(&h).len(), 2);

    h.hover_at(quick);
    h.step();
    let button = PointerButton::Primary;
    let modifiers = Modifiers::NONE;
    let pos = quick;
    h.event(Event::PointerButton {
        pos,
        button,
        pressed: true,
        modifiers,
    });
    h.run_steps(45);
    h.event(Event::PointerButton {
        pos,
        button,
        pressed: false,
        modifiers,
    });
    h.step();
    h.run();
    assert_eq!(h.state().study().picked(pane).map(|p| p.len()), Some(1));
    h.get_by_label("All").click();
    h.run();
    h.get_by_label("2 selected");
    h.key_press(egui::Key::Escape);
    h.run();
    assert!(!h.state().study().picking());
    assert_eq!(marks(&h).len(), 2, "nothing removed");
    Ok(())
}

#[test]
fn a_note_is_written_read_deleted_and_brought_back() -> Out {
    let mut h = reader(&[("pdf", "sample:5")]);
    let (layer, sheet) = page(&h, 0)?;
    let quick = find(&layer, "quick brown")?;
    select(&mut h, 0, "quick brown");
    h.get_by_label("Note").click();
    h.run();
    assert_eq!(noted(&h), [false]);
    let draft = h
        .state()
        .study()
        .note_open()
        .map(|(_, d)| d.map(str::to_owned));
    assert_eq!(draft, Some(Some(String::new())));
    h.event(Event::Text("Check the fox.".into()));
    h.run();
    h.get_by_label("Save").click();
    h.run();
    assert!(h.state().study().note_open().is_none());
    assert_eq!(noted(&h), [true]);
    assert_eq!(ink(&h), [(Pen::Underline, "#ffbe00".to_owned())]);
    press(
        &mut h,
        middle(&layer, sheet, quick + 2)?,
        PointerButton::Primary,
    );
    h.get_by_label("Check the fox.");
    h.get_by_label("Edit").click();
    h.run();
    let draft = h
        .state()
        .study()
        .note_open()
        .and_then(|(_, d)| d.map(str::to_owned));
    assert_eq!(draft.as_deref(), Some("Check the fox."));
    h.key_press(egui::Key::Escape);
    h.run();
    assert_eq!(noted(&h), [true], "Escape keeps the saved note");
    press(
        &mut h,
        middle(&layer, sheet, quick + 2)?,
        PointerButton::Primary,
    );
    h.get_by_label("Delete note").click();
    h.run();
    assert!(noted(&h).is_empty(), "a standalone note mark goes too");
    h.get_by_label("Undo").click();
    h.run();
    assert_eq!(noted(&h), [true]);
    assert_eq!(ink(&h), [(Pen::Underline, "#ffbe00".to_owned())]);
    Ok(())
}

#[test]
fn a_note_on_a_highlight_keeps_its_look_and_deleting_the_note_keeps_the_highlight() -> Out {
    let mut h = reader(&[("pdf", "sample:5")]);
    let (layer, sheet) = page(&h, 0)?;
    let lazy = find(&layer, "lazy")?;
    select(&mut h, 0, "lazy");
    h.get_by_label("Highlight").click();
    h.run();
    assert_eq!(ink(&h), [(Pen::Full, "#ffff00".to_owned())]);
    select(&mut h, 0, "lazy");
    h.get_by_label("Note").click();
    h.run();
    h.event(Event::Text("Keep this highlight.".into()));
    h.run();
    h.get_by_label("Save").click();
    h.run();
    assert_eq!(noted(&h), [true]);
    assert_eq!(ink(&h), [(Pen::Full, "#ffff00".to_owned())]);
    press(
        &mut h,
        middle(&layer, sheet, lazy + 1)?,
        PointerButton::Primary,
    );
    h.get_by_label("Delete note").click();
    h.run();
    assert_eq!(noted(&h), [false], "the highlight stays");
    assert_eq!(ink(&h), [(Pen::Full, "#ffff00".to_owned())]);
    Ok(())
}

#[test]
fn a_cancelled_note_takes_back_only_the_highlight_it_made() -> Out {
    let mut h = reader(&[("pdf", "sample:5")]);
    select(&mut h, 0, "lazy");
    h.get_by_label("Note").click();
    h.run();
    h.key_press(egui::Key::Escape);
    h.run();
    assert!(marks(&h).is_empty(), "the note's highlight went with it");
    select(&mut h, 0, "lazy");
    h.get_by_label("Highlight").click();
    h.run();
    select(&mut h, 0, "lazy");
    h.get_by_label("Note").click();
    h.run();
    h.key_press(egui::Key::Escape);
    h.run();
    assert_eq!(marks(&h).len(), 1, "a highlight made before stays");
    Ok(())
}

#[test]
fn the_notes_panel_lists_highlights_and_filters_to_notes() -> Out {
    let mut h = reader(&[("pdf", "sample:5"), ("sidebar", "notes")]);
    h.get_by_label("No highlights yet");
    select(&mut h, 0, "lazy");
    h.get_by_label("Highlight").click();
    h.run();
    select(&mut h, 0, "quick brown");
    h.get_by_label("Note").click();
    h.run();
    h.event(Event::Text("Check the fox.".into()));
    h.run();
    h.get_by_label("Save").click();
    h.run();
    h.get_by_label("quick brown. Note: Check the fox.");
    h.get_by_label("lazy");
    h.get_by_label("Notes · 1").click();
    h.run();
    assert!(h.query_by_label("lazy").is_none());
    h.get_by_label("quick brown. Note: Check the fox.");
    Ok(())
}

#[test]
fn a_long_note_opens_whole_in_the_notes_panel() -> Out {
    let mut h = reader(&[("pdf", "sample:5"), ("sidebar", "notes")]);
    select(&mut h, 0, "quick brown");
    h.get_by_label("Note").click();
    h.run();
    h.event(Event::Text("Nevermore, quoth the raven. ".repeat(14)));
    h.run();
    h.get_by_label("Save").click();
    h.run();
    h.get_by_label("Show more").click();
    h.run();
    h.get_by_label("Show less").click();
    h.run();
    h.get_by_label("Show more");
    Ok(())
}

#[test]
fn a_notes_row_s_menu_is_menu_wide_not_sidebar_wide() -> Out {
    let mut h = reader(&[("pdf", "sample:5"), ("sidebar", "notes")]);
    select(&mut h, 0, "lazy");
    h.get_by_label("Highlight").click();
    h.run();
    let row = h.get_by_label("lazy").rect();
    press(&mut h, row.center(), PointerButton::Secondary);
    let item = h.get_by_label("Remove highlight").rect();
    assert!(item.width() <= 210.0, "{:.0} wide", item.width());
    assert!(item.width() < row.width() - 40.0, "as wide as its row");
    Ok(())
}

#[test]
fn a_highlight_is_restyled_from_its_menu_but_never_as_the_ai() -> Out {
    let mut h = reader(&[("pdf", "sample:5")]);
    let pane = h.state().active_pane();
    select(&mut h, 0, "quick");
    let (pen, color) = (Pen::Full, None);
    h.state_mut()
        .queue(Sent::Engine(Command::Highlight { pane, pen, color }));
    h.run();
    let (layer, sheet) = page(&h, 0)?;
    let quick = middle(&layer, sheet, find(&layer, "quick")? + 2)?;
    press(&mut h, quick, PointerButton::Secondary);
    h.get_by_role_and_label(Role::RadioButton, "Underline")
        .click();
    h.run();
    assert_eq!(ink(&h), [(Pen::Underline, "#ffff00".to_owned())]);
    h.get_by_label("#ff0000").click();
    h.run();
    assert_eq!(ink(&h), [(Pen::Underline, "#ff0000".to_owned())]);
    h.get_by_role_and_label(Role::RadioButton, "Half highlight")
        .click();
    h.run();
    h.get_by_label("#a58af0").click();
    h.run();
    assert_eq!(ink(&h), [(Pen::Half, "#a58af0".to_owned())]);
    h.get_by_role_and_label(Role::RadioButton, "Highlight")
        .click();
    h.run();
    assert_eq!(ink(&h), [(Pen::Full, "#ffff00".to_owned())], "its own");
    assert!(h.get_by_label("#a58af0").accesskit_node().is_disabled());
    h.get_by_label("#a58af0").click();
    h.run();
    assert_eq!(ink(&h), [(Pen::Full, "#ffff00".to_owned())]);
    Ok(())
}

#[test]
fn an_ai_mark_s_menu_offers_no_restyle() -> Out {
    let mut h = reader(&[
        ("pdf", "sample:5"),
        ("selection", "0:quick"),
        ("gloss", "open"),
    ]);
    h.run();
    let (layer, sheet) = page(&h, 0)?;
    let at = middle(&layer, sheet, find(&layer, "quick")? + 2)?;
    press(&mut h, at, PointerButton::Secondary);
    h.get_by_label("Remove highlight");
    assert!(
        h.query_by_role_and_label(Role::RadioButton, "Underline")
            .is_none()
    );
    Ok(())
}

#[test]
fn the_notes_panel_copies_and_offers_to_export_what_it_shows() -> Out {
    let mut h = reader(&[
        ("pdf", "sample:5"),
        ("sidebar", "notes"),
        ("selection", "0:lazy"),
        ("highlight", "full"),
        ("selection", "0:quick_brown"),
        ("noted", "Check_the_fox."),
    ]);
    for _ in 0..4 {
        h.run();
    }
    h.get_by_label("Copy all as Markdown").click();
    h.step();
    let md = copied(&h).ok_or("nothing copied")?;
    assert!(
        md.contains("> quick brown\n\n**Note:** Check the fox.\n\n*Page 1*"),
        "{md}"
    );
    assert!(
        md.find("quick brown") < md.find("> lazy"),
        "in reading order"
    );
    h.run();
    h.get_by_label("Copied 2 highlights · 1 note");
    h.get_by_label("Notes · 1").click();
    h.run();
    h.get_by_label("Copy all as Markdown").click();
    h.step();
    let md = copied(&h).ok_or("nothing copied")?;
    assert!(!md.contains("lazy"), "{md}");
    h.run();
    h.get_by_label("Export…").click();
    h.run();
    h.get_by_label("Export 1 highlight · 1 note");
    for format in ["Markdown (.md)", "Plain text (.txt)", "JSON (.json)"] {
        h.get_by_label(format);
    }
    Ok(())
}

#[test]
fn the_notes_panel_groups_by_chapter_and_searches() -> Out {
    let mut h = reader(&[
        ("pdf", "sample:5"),
        ("sidebar", "notes"),
        ("selection", "0:lazy"),
        ("highlight", "full"),
        ("selection", "1:quick_brown"),
        ("noted", "Check_the_fox."),
    ]);
    for _ in 0..4 {
        h.run();
    }
    h.get_by_label("Chapter 1: Opening, 1");
    h.get_by_label("1.1 Scrolling, 1");
    h.get_by_label("Search notes").click();
    h.run();
    h.event(Event::Text("FOX".into()));
    h.run();
    assert!(h.query_by_label("lazy").is_none());
    assert!(h.query_by_label("Chapter 1: Opening, 1").is_none());
    h.get_by_label("quick brown. Note: Check the fox.");
    h.get_by_label("Copy all as Markdown").click();
    h.step();
    let md = copied(&h).ok_or("nothing copied")?;
    assert!(!md.contains("lazy"), "{md}");
    h.run();
    h.get_by_label("Search notes").click();
    h.run();
    h.event(Event::Text(" zebra".into()));
    h.run();
    h.get_by_label("No matches");
    h.get_by_label("Clear search").click();
    h.run();
    h.get_by_label("lazy");
    h.get_by_label("quick brown. Note: Check the fox.");
    Ok(())
}

#[test]
fn a_page_is_bookmarked_listed_and_taken_back_with_undo() -> Out {
    let mut h = reader(&[("pdf", "sample:5"), ("sidebar", "notes")]);
    h.run();
    h.key_press_modifiers(Modifiers::COMMAND, egui::Key::D);
    h.run();
    h.get_by_label_contains("Bookmark, page 1: ");
    let pane = h.state().active_pane();
    assert!(h.state().marks(pane).is_empty());
    h.key_press(egui::Key::ArrowRight);
    h.run();
    assert_eq!(current(&h), Some(1));
    h.key_press_modifiers(Modifiers::COMMAND, egui::Key::D);
    h.run();
    h.get_by_label("Bookmarks · 2").click();
    h.run();
    h.get_by_label_contains("Bookmark, page 1: ").click();
    h.run();
    assert_eq!(current(&h), Some(0), "a bookmark goes to its page");
    h.key_press_modifiers(Modifiers::COMMAND, egui::Key::D);
    h.run();
    assert!(h.query_by_label_contains("Bookmark, page 1: ").is_none());
    h.get_by_label("Removed bookmark");
    h.get_by_label("Undo").click();
    h.run();
    h.get_by_label_contains("Bookmark, page 1: ");
    h.get_by_label_contains("Bookmark, page 2: ");
    Ok(())
}

#[test]
fn picked_highlights_are_restyled_together_where_each_may_be() -> Out {
    let mut h = reader(&[("pdf", "sample:5")]);
    let pane = h.state().active_pane();
    for (word, pen) in [("quick", Pen::Full), ("lazy", Pen::Underline)] {
        select(&mut h, 0, word);
        let color = None;
        h.state_mut()
            .queue(Sent::Engine(Command::Highlight { pane, pen, color }));
        h.run();
    }
    let (layer, sheet) = page(&h, 0)?;
    let quick = middle(&layer, sheet, find(&layer, "quick")? + 2)?;
    let lazy = middle(&layer, sheet, find(&layer, "lazy")? + 1)?;
    press(&mut h, quick, PointerButton::Secondary);
    h.get_by_label("Select several").click();
    h.run();
    press(&mut h, lazy, PointerButton::Primary);
    h.get_by_label("Style…").click();
    h.run();
    h.get_by_label("Style of 2 highlights");
    let sorted = |h: &H| {
        let mut v = ink(h);
        v.sort_by(|a, b| a.1.cmp(&b.1));
        v
    };
    let before = sorted(&h);
    h.get_by_label("Half highlight").click();
    h.run();
    let half = [
        (Pen::Half, "#1677ff".to_owned()),
        (Pen::Half, "#ffff00".to_owned()),
    ];
    assert_eq!(sorted(&h), half);
    h.run_steps(6);
    h.get_by_label("Restyled 2 highlights");
    h.get_by_label("Undo").click();
    h.run();
    assert_eq!(sorted(&h), before);
    assert!(h.state().study().picking(), "still picking");
    h.get_by_label("Style…").click();
    h.run();
    h.get_by_label("#ff0000").click();
    h.run();
    let red = [
        (Pen::Underline, "#ff0000".to_owned()),
        (Pen::Full, "#ffff00".to_owned()),
    ];
    assert_eq!(sorted(&h), red);
    h.run_steps(6);
    h.get_by_label("Restyled 1 of 2 highlights");
    Ok(())
}
