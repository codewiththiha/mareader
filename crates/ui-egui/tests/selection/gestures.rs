//! Empty-space panning, footnotes, figure zoom, and pane drag-lift.

use egui_kittest::kittest::{NodeT as _, Queryable as _};

use super::*;

#[test]
fn dragging_empty_space_pans_and_a_quick_release_flings() -> Out {
    let mut h = reader();
    let (layer, sheet) = page_one(&h)?;
    h.hover_at(edge(&layer, sheet, find(&layer, "Sphinx")?, false)?);
    h.run();
    let from = pos2(sheet.rect.left() + 20.0, sheet.rect.top() + 300.0);
    h.hover_at(from);
    h.run();
    let cursor = h.output().platform_output.cursor_icon;
    assert_eq!(cursor, egui::CursorIcon::Grab);
    let before = top(&h).ok_or("page one off screen")?;
    let to = from - egui::vec2(0.0, 120.0);
    h.step();
    button(&mut h, from, true);
    for k in 1..=4 {
        h.hover_at(from + (to - from) * (k as f32 / 4.0));
        h.step();
    }
    assert_eq!(
        h.output().platform_output.cursor_icon,
        egui::CursorIcon::Grabbing
    );
    h.run_steps(12);
    button(&mut h, to, false);
    h.run();
    let after = top(&h).ok_or("page one scrolled away")?;
    assert!((before - after - 120.0).abs() < 2.0, "{before} -> {after}");
    assert!(!selected(&h), "panning selects nothing");
    let from = to;
    let to = from - egui::vec2(0.0, 120.0);
    h.hover_at(from);
    h.step();
    button(&mut h, from, true);
    for k in 1..=4 {
        h.hover_at(from + (to - from) * (k as f32 / 4.0));
        h.step();
    }
    button(&mut h, to, false);
    h.run();
    let flung = top(&h).unwrap_or(f32::NEG_INFINITY);
    assert!(after - flung > 160.0, "{after} -> {flung}");
    Ok(())
}

#[test]
fn a_book_s_footnote_opens_in_place_and_can_be_followed() -> Out {
    let mut app = MareaderApp::default();
    for (k, v) in [
        ("workers", "0"),
        ("epub", "sample:2"),
        ("view", "single"),
        ("animations", "false"),
    ] {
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
    let pane = h.state().active_pane();
    let doc = h
        .state()
        .documents()
        .reading(pane)
        .ok_or("no book")?
        .document;
    let note = |l: &mareader_pdf::Link| match &l.target {
        LinkTarget::Note { page, text } => Some((l.bounds, *page, text.clone())),
        _ => None,
    };
    let (page, (bounds, to, text)) = (0..doc.page_count())
        .find_map(|p| Some((p, doc.text_layer(p).ok()?.links.iter().find_map(note)?)))
        .ok_or("no footnote")?;
    assert_eq!(text, "A note opens in a card on its mark.");
    h.state_mut()
        .queue(Sent::Engine(Command::GoTo { pane, page }));
    h.run();
    let sheet = *h
        .state()
        .documents()
        .sheets(pane)
        .first()
        .ok_or("no sheet")?;
    let mark = sheet.to_screen(bounds).center();
    clicks(&mut h, mark, 1);
    h.run();
    h.get_by_label(&text);
    assert_eq!(h.state().documents().current(pane), Some(page));
    h.key_press(egui::Key::Escape);
    h.run();
    assert!(h.query_by_label(&text).is_none(), "Escape closes it");
    h.run_steps(40);
    clicks(&mut h, mark, 1);
    h.run();
    h.get_by_label(&format!("Go to page {}", to + 1)).click();
    h.run_steps(10);
    h.run();
    assert!(h.query_by_label(&text).is_none());
    assert_eq!(h.state().documents().current(pane), Some(to));
    Ok(())
}

#[test]
fn a_double_click_opens_a_book_s_picture_large() -> Out {
    let mut app = MareaderApp::default();
    for (k, v) in [
        ("workers", "0"),
        ("epub", "sample:2"),
        ("view", "single"),
        ("animations", "false"),
    ] {
        app.set_option(k, v).ok();
    }
    let mut h = Harness::builder()
        .allow_missing_glyphs()
        .with_size(egui::vec2(1000.0, 1400.0))
        .with_step_dt(1.0 / 60.0)
        .with_max_steps(200)
        .build_eframe(|_| app);
    h.run_steps(3);
    h.run();
    let pane = h.state().active_pane();
    let doc = h
        .state()
        .documents()
        .reading(pane)
        .ok_or("no book")?
        .document;
    let (page, picture) = (0..doc.page_count())
        .find_map(|p| Some((p, *doc.pictures(p).first()?)))
        .ok_or("no picture")?;
    h.state_mut()
        .queue(Sent::Engine(Command::GoTo { pane, page }));
    h.run();
    let sheet = *h
        .state()
        .documents()
        .sheets(pane)
        .iter()
        .find(|s| s.page == page)
        .ok_or("no sheet")?;
    let at = clear_of_bars(&h, sheet.to_screen(picture))?;
    clicks(&mut h, at, 2);
    for _ in 0..200 {
        h.step();
        if h.query_by_label("Zoom in").is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    h.run();
    let shown = h.query_by_label_contains("Picture, ").is_some();
    assert!(shown, "the picture's viewer");
    let zoom = |h: &H| {
        h.query_by_label_contains("%")
            .and_then(|n| n.accesskit_node().label())
    };
    let before = zoom(&h);
    h.get_by_label("Zoom in").click();
    h.run();
    assert_ne!(zoom(&h), before, "zoomed");
    h.key_press(egui::Key::Escape);
    h.run();
    assert!(h.query_by_label("Zoom in").is_none(), "Escape closes it");
    assert_eq!(h.state().documents().current(pane), Some(page));
    Ok(())
}

#[test]
fn a_double_click_opens_a_pdf_s_figure_large() -> Out {
    let mut app = MareaderApp::default();
    for (k, v) in [
        ("workers", "0"),
        ("pdf", "figures:3"),
        ("view", "single"),
        ("animations", "false"),
    ] {
        app.set_option(k, v).ok();
    }
    let mut h = Harness::builder()
        .allow_missing_glyphs()
        .with_size(egui::vec2(1000.0, 1400.0))
        .with_step_dt(1.0 / 60.0)
        .with_max_steps(200)
        .build_eframe(|_| app);
    h.run_steps(3);
    h.run();
    let pane = h.state().active_pane();
    let doc = h
        .state()
        .documents()
        .reading(pane)
        .ok_or("no pdf")?
        .document;
    let figure = *doc.text_layer(0)?.figures.first().ok_or("no figure")?;
    let sheet = *h
        .state()
        .documents()
        .sheets(pane)
        .first()
        .ok_or("no sheet")?;
    let at = clear_of_bars(&h, sheet.to_screen(figure))?;
    h.hover_at(at);
    h.run();
    for _ in 0..2 {
        button(&mut h, at, true);
        button(&mut h, at, false);
    }
    for _ in 0..600 {
        h.step();
        if h.query_by_label("Zoom in").is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    h.run_steps(5);
    h.run();
    assert!(
        h.query_by_label("Figure on page 1").is_some(),
        "the figure's viewer"
    );
    h.get_by_label("Close picture").click();
    h.run_steps(5);
    h.run();
    assert!(h.query_by_label("Zoom in").is_none(), "Close closes it");
    Ok(())
}

#[test]
fn a_held_pane_lifts_and_moves_where_it_is_let_go() -> Out {
    let mut app = MareaderApp::default();
    for (k, v) in [
        ("workers", "0"),
        ("animations", "false"),
        ("panes", "2"),
        ("focus", "1"),
        ("pdf", "sample:5"),
        ("focus", "2"),
        ("pdf", "sample:5"),
    ] {
        app.set_option(k, v).ok();
    }
    let mut h = Harness::builder()
        .allow_missing_glyphs()
        .with_size(egui::vec2(1400.0, 800.0))
        .with_step_dt(1.0 / 60.0)
        .with_max_steps(200)
        .build_eframe(|_| app);
    h.run_steps(3);
    h.run();
    let [first, second] = h.state().panes()[..] else {
        return Err("two panes".into());
    };
    let rect = |h: &H, pane| {
        let rects = h.state().pane_rects().to_vec();
        rects
            .into_iter()
            .find(|(id, _)| *id == pane)
            .map(|(_, r)| r)
    };
    let sheet = *h
        .state()
        .documents()
        .sheets(first)
        .first()
        .ok_or("no sheet")?;
    let blank = mareader_pdf::Bounds {
        x0: 560.0,
        y0: 300.0,
        x1: 580.0,
        y1: 320.0,
    };
    let at = sheet.to_screen(blank).center();
    let before = rect(&h, first);
    h.hover_at(at);
    h.run();
    button(&mut h, at, true);
    for _ in 0..70 {
        h.step();
    }
    assert!(h.query_by_label_contains("Moving ").is_some(), "lifted");
    let home = before.ok_or("no first pane")?;
    let to = rect(&h, second).ok_or("no second pane")?;
    assert!(
        rect(&h, first).is_none(),
        "the lifted pane leaves the layout"
    );
    assert!(to.left() <= home.left() + 1.0, "the rest fills its space");
    let right = egui::pos2(to.right() - 20.0, to.center().y);
    h.hover_at(right);
    h.step();
    h.get_by_label("Release to move right of this pane");
    button(&mut h, right, false);
    h.run();
    assert_eq!(h.state().panes(), [second, first]);
    assert!(h.query_by_label_contains("Moving ").is_none());
    let sheet = *h
        .state()
        .documents()
        .sheets(first)
        .first()
        .ok_or("no sheet")?;
    let at = sheet.to_screen(blank).center();
    h.hover_at(at);
    h.run();
    button(&mut h, at, true);
    for _ in 0..70 {
        h.step();
    }
    let middle = rect(&h, second).ok_or("no second pane")?.center();
    h.hover_at(middle);
    h.step();
    h.get_by_label("Release to swap panes");
    h.key_press(egui::Key::Escape);
    button(&mut h, middle, false);
    h.run();
    assert_eq!(h.state().panes(), [second, first], "Escape keeps them");
    assert!(
        rect(&h, first).is_some_and(|r| r.width() < 800.0),
        "split again"
    );
    Ok(())
}
