//! The AI glow round a word whose answer is still coming, headless.

use std::time::{Duration, Instant};

use egui::PointerButton;
use egui_kittest::kittest::Queryable as _;
use mareader_engine::command::Command;
use mareader_ui_egui::glow;
use mareader_ui_egui::ui_command::Sent;

use super::{H, Out, middle, press};
use crate::common::{ai_reader as reader, find, page};

fn asking(h: &H) -> usize {
    h.state().session().study().asking_marks().len()
}

#[test]
fn a_word_glows_while_its_answer_comes_even_with_its_card_shut() -> Out {
    let mut h = reader(&[("pdf", "sample:5")]);
    h.state_mut().set_option("explain", "slow:80")?;
    let pane = h.state().active_pane();
    h.state_mut().queue(Sent::Engine(Command::SelectText {
        pane,
        page: 0,
        text: "quick".into(),
    }));
    h.run();
    h.get_by_label("AI Dictionary").click();
    h.run_steps(4);
    assert_eq!(asking(&h), 1, "the answer is coming");
    assert!(glow::shown(&h.ctx) >= 1, "its word glows");
    h.key_press(egui::Key::Escape);
    h.run_steps(4);
    assert!(!h.state().study().card_open());
    assert!(glow::shown(&h.ctx) >= 1, "still glowing");
    let start = Instant::now();
    while asking(&h) > 0 && start.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(5));
        h.run_steps(1);
    }
    assert_eq!(asking(&h), 0, "the answer came");
    h.run_steps(4);
    assert_eq!(glow::shown(&h.ctx), 0, "the glow is gone");
    assert!(!h.state().study().card_open(), "the card stays shut");
    let (layer, sheet) = page(&h, 0)?;
    let at = middle(&layer, sheet, find(&layer, "quick")? + 2)?;
    press(&mut h, at, PointerButton::Primary);
    let pos = h.state().study().card_answer().map(|a| a.pos.clone());
    assert_eq!(pos.as_deref(), Some("adjective"));
    Ok(())
}
