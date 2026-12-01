//! Compact icon vs labelled toast action buttons.

use egui_kittest::kittest::Queryable as _;
use mareader_engine::command::Command;
use mareader_engine::study_mode::OPEN_CARDS;
use mareader_engine::toast::Toast;
use mareader_ui_egui::ui_command::{Sent, UiCommand};

#[test]
fn compact_and_labelled_toast_actions_keep_their_widths_and_fire() {
    let mut h = crate::common::ai_reader(&[("pdf", "sample:5")]);
    let pane = h.state().active_pane();

    let toast = Toast::info("Open the cards for pages 4–5? 3:31 left.")
        .action(OPEN_CARDS, Command::GoTo { pane, page: 3 });
    h.state_mut().queue(Sent::Ui(UiCommand::Notify(toast)));
    h.run_steps(15);
    assert!(h.get_by_label(OPEN_CARDS).rect().width() <= 33.0);
    h.get_by_label(OPEN_CARDS).click();
    h.run_steps(30);
    assert_eq!(h.state().documents().reading(pane).unwrap().current, 3);
    assert!(h.query_by_label(OPEN_CARDS).is_none());

    let resume = Toast::error("Couldn't organize the books.")
        .action("Resume", Command::GoTo { pane, page: 1 });
    h.state_mut().queue(Sent::Ui(UiCommand::Notify(resume)));
    h.run_steps(15);
    assert!(h.get_by_label("Resume").rect().width() > 32.0);
    h.get_by_label("Resume").click();
    h.run_steps(30);
    assert_eq!(h.state().documents().reading(pane).unwrap().current, 1);
    assert!(h.query_by_label("Resume").is_none());
}
