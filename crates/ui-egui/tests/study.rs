//! The selection bar, Explain, marks and the word card, headless.

mod asks;
#[cfg(not(target_arch = "wasm32"))]
mod glow;
mod notes;

use egui::accesskit::Role;
use egui::{Event, Modifiers, PointerButton, Pos2, Rect};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use mareader_engine::command::Command;
use mareader_engine::study::words;
use mareader_library::{Pen, Spot};
use mareader_pdf::TextLayer;
use mareader_session::Anchor;
use mareader_ui_egui::MareaderApp;
use mareader_ui_egui::selection::Sheet;
use mareader_ui_egui::ui_command::Sent;

use crate::common::{Dials, ai_reader as reader, find, page};

type H = Harness<'static, MareaderApp>;

type Out = Result<(), Box<dyn std::error::Error>>;

/// Character `i`'s middle on screen.
fn middle(layer: &TextLayer, sheet: Sheet, i: usize) -> Result<Pos2, String> {
    let c = layer.text.chars().get(i).ok_or("no such character")?;
    Ok(sheet.to_screen(c.bounds).center())
}

fn press(h: &mut H, pos: Pos2, button: PointerButton) {
    h.hover_at(pos);
    h.step();
    for pressed in [true, false] {
        h.event(Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        });
        h.step();
    }
    h.run();
}

fn double_click(h: &mut H, pos: Pos2) {
    h.hover_at(pos);
    h.step();
    for _ in 0..2 {
        for pressed in [true, false] {
            h.event(Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
            h.step();
        }
    }
    h.run();
}

/// Selects the first `text` on `page`, as a drag would.
fn select(h: &mut H, page: usize, text: &str) {
    let pane = h.state().active_pane();
    let text = text.to_owned();
    h.state_mut()
        .queue(Sent::Engine(Command::SelectText { pane, page, text }));
    h.run();
}

fn marks(h: &H) -> Vec<Spot> {
    let pane = h.state().active_pane();
    h.state().marks(pane).into_iter().map(|m| m.spot).collect()
}

fn noted(h: &H) -> Vec<bool> {
    let pane = h.state().active_pane();
    h.state().marks(pane).iter().map(|m| m.noted).collect()
}

fn ink(h: &H) -> Vec<(Pen, String)> {
    let pane = h.state().active_pane();
    let shown = h.state().marks(pane);
    shown
        .iter()
        .map(|m| (m.ink.pen, m.ink.color.to_hex()))
        .collect()
}

/// What reached the clipboard this frame.
fn copied(h: &H) -> Option<String> {
    let commands = &h.output().platform_output.commands;
    commands.iter().find_map(|c| match c {
        egui::OutputCommand::CopyText(t) => Some(t.clone()),
        _ => None,
    })
}

fn current(h: &H) -> Option<usize> {
    let pane = h.state().active_pane();
    h.state().documents().reading(pane).map(|r| r.current)
}

#[test]
fn explain_marks_the_word_and_its_card_comes_back_on_a_click() -> Out {
    let mut h = reader(&[("pdf", "sample:5")]);
    let (layer, sheet) = page(&h, 0)?;
    let quick = find(&layer, "quick")?;
    double_click(&mut h, middle(&layer, sheet, quick + 2)?);
    let pane = h.state().active_pane();
    assert!(h.state().documents().selection(pane).is_some());
    // Released: the bar is up under the word.
    h.get_by_label("Copy");
    h.get_by_label("AI Dictionary").click();
    h.run();
    let study = h.state().study();
    assert_eq!(study.card_word(), Some("quick"));
    let pos = study.card_answer().map(|a| a.pos.clone());
    assert_eq!(pos.as_deref(), Some("adjective"));
    assert!(h.state().documents().selection(pane).is_none());
    let spots = marks(&h);
    assert!(
        matches!(spots.as_slice(), [Spot::Page { page: 0, .. }]),
        "{spots:?}"
    );
    h.get_by_label("Synonyms");
    // Who answered, and a way to ask the AI chosen now.
    h.get_by_label("Sample answers");
    h.get_by_label("Ask again");

    // A click elsewhere closes the card; a click on the mark brings it.
    let blank = sheet.rect.left_top() + egui::vec2(12.0, 12.0);
    press(&mut h, blank, PointerButton::Primary);
    assert!(!h.state().study().card_open());
    press(
        &mut h,
        middle(&layer, sheet, quick + 1)?,
        PointerButton::Primary,
    );
    assert_eq!(h.state().study().card_word(), Some("quick"));
    // Explaining the same word there again keeps one mark.
    select(&mut h, 0, "quick");
    h.state_mut().queue(Sent::Engine(Command::Explain(pane)));
    h.run();
    assert_eq!(marks(&h).len(), 1);
    Ok(())
}

#[test]
fn a_right_click_removes_a_mark_and_undo_brings_it_back() -> Out {
    let mut h = reader(&[
        ("pdf", "sample:5"),
        ("selection", "0:quick"),
        ("gloss", "open"),
    ]);
    h.run();
    assert_eq!(marks(&h).len(), 1, "the options mark the word");
    let (layer, sheet) = page(&h, 0)?;
    let at = middle(&layer, sheet, find(&layer, "quick")? + 2)?;
    press(&mut h, at, PointerButton::Secondary);
    assert!(!h.state().study().card_open(), "the menu replaces the card");
    h.get_by_label("Remove highlight").click();
    h.run();
    assert!(marks(&h).is_empty());
    h.get_by_label("Undo").click();
    h.run();
    assert_eq!(marks(&h).len(), 1);
    Ok(())
}

#[test]
fn a_mark_s_menu_rides_along_with_its_words_as_the_page_scrolls() -> Out {
    let mut h = reader(&[
        ("pdf", "sample:5"),
        ("selection", "0:quick"),
        ("gloss", "open"),
    ]);
    h.run();
    let (layer, sheet) = page(&h, 0)?;
    let i = find(&layer, "quick")?;
    let at = middle(&layer, sheet, i + 2)?;
    press(&mut h, at, PointerButton::Secondary);
    let words = |h: &H| -> Result<Rect, String> {
        let (layer, sheet) = page(h, 0)?;
        let first = middle(&layer, sheet, i)?;
        let last = middle(&layer, sheet, i + 4)?;
        Ok(Rect::from_two_pos(first, last))
    };
    // Snug against its words: just under them, or just over.
    let snug = |menu: Rect, w: Rect| {
        let gap = (menu.top() - w.bottom())
            .abs()
            .min((menu.bottom() - w.top()).abs());
        gap < 16.0
    };
    let before = words(&h)?;
    let menu = h.state().study().menu_rect().ok_or("a menu")?;
    assert!(snug(menu, before), "{menu:?} beside {before:?}");
    h.hover_at(at);
    h.event(Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -60.0),
        modifiers: Modifiers::NONE,
        source: egui::MouseWheelSource::Wheel,
        phase: egui::TouchPhase::Move,
    });
    h.run();
    let after = words(&h)?;
    assert!(
        (before.top() - after.top()).abs() > 10.0,
        "the page scrolled"
    );
    let menu = h.state().study().menu_rect().ok_or("the menu stays")?;
    assert!(snug(menu, after), "{menu:?} follows {after:?}");
    Ok(())
}

#[test]
fn a_phrase_is_not_explained_and_nothing_is_marked() -> Out {
    let mut h = reader(&[("pdf", "sample:5")]);
    let pane = h.state().active_pane();
    select(&mut h, 0, "quick brown");
    assert!(h.state().documents().selection(pane).is_some());
    h.state_mut().queue(Sent::Engine(Command::Explain(pane)));
    h.run();
    assert!(!h.state().study().card_open());
    assert!(marks(&h).is_empty());
    Ok(())
}

#[test]
fn a_book_s_mark_is_found_again_after_the_type_changes() -> Out {
    let mut h = reader(&[("epub", "sample:2"), ("view", "single")]);
    let pane = h.state().active_pane();
    let page = (0..8).find(|&p| {
        select(&mut h, p, "customs");
        h.state().documents().selection(pane).is_some()
    });
    let page = page.ok_or("no customs in the sample")?;
    h.state_mut()
        .queue(Sent::Engine(Command::GoTo { pane, page }));
    h.run();
    h.state_mut().queue(Sent::Engine(Command::Explain(pane)));
    h.run();
    assert_eq!(h.state().study().card_word(), Some("customs"));
    let spots = marks(&h);
    let [Spot::Text { block, start, end }] = spots.as_slice() else {
        return Err(format!("{spots:?}").into());
    };
    let (block, bytes) = (*block, *start..*end);
    assert_eq!(bytes.len(), "customs".len());

    h.state_mut().set_option("text_size", "30")?;
    h.run_steps(10);
    h.run();
    let reading = h.state().documents().reading(pane).ok_or("no book")?;
    let doc = reading.document;
    let anchor = Anchor {
        block,
        offset: bytes.start,
    };
    let page = doc.locate(anchor).ok_or("not located")?;
    let layer = doc.text_layer(page)?;
    let chars = words::find(&layer, block, bytes).ok_or("not found again")?;
    assert_eq!(layer.text.text(chars), "customs");
    Ok(())
}

#[test]
fn a_library_book_keeps_its_marks() -> Out {
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("sample.pdf");
    std::fs::write(&file, mareader_pdf::sample::pdf(5, "A Kept Sample"))?;
    let path = file.to_string_lossy().into_owned();
    let mut h = reader(&[("pdf", path.as_str())]);
    h.run_steps(5);
    h.run();
    let pane = h.state().active_pane();
    select(&mut h, 0, "quick");
    h.state_mut().queue(Sent::Engine(Command::Explain(pane)));
    h.run();
    let lib = h.state().library();
    let book = lib.books().next().ok_or("not in the library")?.id;
    let kept: Vec<String> = lib.marks(book).iter().map(|m| m.word.clone()).collect();
    assert_eq!(kept, ["quick"]);
    let said = lib.marks(book).first().and_then(|m| m.gloss.value.clone());
    assert_eq!(said.map(|g| g.by).as_deref(), Some("Sample answers"));
    // Another AI keeps the answer: the card comes back answered, unasked.
    h.state_mut().set_option("explain", "none")?;
    select(&mut h, 0, "quick");
    h.state_mut().queue(Sent::Engine(Command::Explain(pane)));
    h.run();
    assert!(h.state().study().card_answer().is_some());
    Ok(())
}

#[test]
fn the_options_turn_to_the_page_and_open_the_card() -> Out {
    let opts = [
        ("epub", "sample:2"),
        ("selection", "1:customs"),
        ("gloss", "open"),
    ];
    let mut h = reader(&opts);
    h.run_steps(10);
    let pane = h.state().active_pane();
    let docs = h.state().documents();
    let pages: Vec<usize> = docs.sheets(pane).iter().map(|s| s.page).collect();
    let state = format!("{:?} {pages:?} {:?}", marks(&h), docs.selection(pane));
    assert_eq!(h.state().study().card_word(), Some("customs"), "{state}");
    assert_eq!(marks(&h).len(), 1);
    Ok(())
}

#[test]
fn the_bar_highlights_and_underlines_and_a_click_offers_removal() -> Out {
    let mut h = reader(&[("pdf", "sample:5")]);
    let (layer, sheet) = page(&h, 0)?;
    let quick = find(&layer, "quick brown")?;
    select(&mut h, 0, "quick brown");
    // All three highlighters are offered by default.
    assert!(h.query_by_label("Half highlight").is_some());
    h.get_by_label("Highlight").click();
    h.run();
    let pane = h.state().active_pane();
    assert!(h.state().documents().selection(pane).is_none());
    let (from, to) = ([0, quick], [0, quick + 11]);
    assert_eq!(marks(&h), [Spot::Chars { from, to }]);
    select(&mut h, 0, "lazy");
    h.get_by_label("Underline").click();
    h.run();
    let pens: Vec<Pen> = h.state().marks(pane).iter().map(|m| m.ink.pen).collect();
    assert_eq!(pens, [Pen::Full, Pen::Underline]);
    let yellow = h.state().settings().study.highlights.full;
    assert_eq!(
        h.state().marks(pane).first().map(|m| m.ink.color),
        Some(yellow)
    );
    // A click on the reader's own highlight offers removal, not a card.
    press(
        &mut h,
        middle(&layer, sheet, quick + 2)?,
        PointerButton::Primary,
    );
    assert_eq!(h.state().study().card_word(), None);
    h.get_by_label("Remove highlight").click();
    h.run();
    assert_eq!(marks(&h).len(), 1);
    Ok(())
}

#[test]
fn asking_for_a_colour_each_time_never_offers_the_ai_look() -> Out {
    use mareader_settings::{BarItem, PickColor};
    let mut h = reader(&[("pdf", "sample:5")]);
    let violet = h.state().settings().study.highlights.ai.color.to_hex();
    h.dial(|s| s.study.highlights.pick = PickColor::Ask);
    assert!(
        h.state()
            .settings()
            .study
            .highlights
            .bar
            .contains(&BarItem::Highlight(Pen::Half))
    );
    select(&mut h, 0, "quick");
    h.get_by_label("Highlight").click();
    h.run();
    // The AI marks words in violet with this pen, so it is left out.
    assert!(h.query_by_label(&violet).is_none());
    h.get_by_label("#ffbe00").click();
    h.run();
    let pane = h.state().active_pane();
    let shown = h.state().marks(pane);
    let ink = shown.first().map(|m| (m.ink.pen, m.ink.color.to_hex()));
    assert_eq!(ink, Some((Pen::Full, "#ffbe00".to_owned())));
    // Half was added to the menu, where the AI's colour is fine.
    select(&mut h, 0, "lazy");
    h.get_by_label("Half highlight").click();
    h.run();
    h.get_by_label(&violet);
    Ok(())
}

#[test]
fn the_options_highlight_a_book_across_its_blocks() -> Out {
    let opts = [
        ("epub", "sample:2"),
        ("selection", "1:customs"),
        ("highlight", "underline"),
    ];
    let mut h = reader(&opts);
    h.run_steps(10);
    let spots = marks(&h);
    assert!(
        matches!(spots.as_slice(), [Spot::Blocks { .. }]),
        "{spots:?}"
    );
    Ok(())
}

#[test]
fn the_highlights_tab_sets_colours_the_menu_and_keeps_the_ai_look() {
    use {mareader_appearance::Rgb, mareader_engine::settings::Tab};
    let mut h = reader(&[("pdf", "sample")]);
    h.set_size(egui::vec2(1000.0, 1200.0));
    h.state_mut()
        .queue(Sent::Engine(Command::OpenSettings(Tab::Highlights)));
    h.run();
    // The AI marks words with this pen and colour: it can't be picked.
    h.get_by_label("Highlight #a58af0").click();
    h.get_by_label("Highlight #ffbe00").click();
    h.run();
    let look = &h.state().settings().study.highlights;
    assert_eq!(look.full, Rgb(0xff, 0xbe, 0x00));
    // The obsolete menu visibility and ordering controls are gone.
    assert!(h.query_by_label("Move Copy down").is_none());
    // Half takes violet, then the AI takes Half: Half moves on.
    h.get_by_label("Half highlight #a58af0").click();
    h.run();
    // The AI's look waits in the AI tab, under its name.
    h.get_by_label("Change in AI").click();
    h.run();
    h.get_by_role_and_label(Role::Button, "AI Dictionary")
        .click();
    h.run();
    let ai_half = h.get_by_role_and_label(Role::Button, "Half highlight");
    ai_half.scroll_to_me();
    h.run();
    h.get_by_role_and_label(Role::Button, "Half highlight")
        .click();
    h.run();
    let look = &h.state().settings().study.highlights;
    assert_eq!(look.ai.pen, Pen::Half);
    assert_ne!(look.half, look.ai.color);
}

#[test]
fn marks_kept_off_the_pens_show_only_while_in_use() {
    use mareader_engine::settings::Tab;
    let mut h = reader(&[("pdf", "sample"), ("explain", "none")]);
    h.set_size(egui::vec2(1000.0, 1200.0));
    h.state_mut()
        .queue(Sent::Engine(Command::OpenSettings(Tab::Highlights)));
    h.run();
    // Only Notes shows until an AI model or CEFR dataset is ready.
    assert!(h.query_by_label("Change in AI").is_none());
    assert!(h.query_by_label("Change in Vocabulary").is_none());
    assert!(h.query_by_label("Study recall").is_none());
    assert!(h.query_by_label("Other marks").is_some());
    let notes = h.get_by_role_and_label(Role::Button, "Notes");
    notes.scroll_to_me();
    h.run();
    h.get_by_role_and_label(Role::Button, "Notes").click();
    h.run();
    assert_eq!(h.state().settings_window().tab(), Tab::Highlights);
    let half = h.get_by_role_and_label(Role::Button, "Half highlight");
    half.scroll_to_me();
    h.run();
    h.get_by_role_and_label(Role::Button, "Half highlight")
        .click();
    h.run();
    let look = &h.state().settings().study.highlights;
    assert_eq!(look.note.pen, Pen::Half);
    assert_ne!(look.half, look.note.color);
}
