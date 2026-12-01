//! Read-aloud player positioning across split panes and player toast islands.

use egui_kittest::kittest::Queryable as _;
use mareader_engine::command::Command;
use mareader_engine::read_aloud::ReadFrom;
use mareader_ui_egui::ui_command::Sent;

use super::{reader_sized, start};

#[test]
fn with_its_book_closed_the_player_centres_on_the_pane_in_front() {
    let mut h = reader_sized(12, egui::vec2(1400.0, 800.0));
    start(&mut h, ReadFrom::default());
    let read = h.state().active_pane();
    let split = Command::Split(mareader_workspace::SplitAxis::Horizontal);
    h.state_mut().queue(Sent::Engine(split));
    h.run();
    h.state_mut().set_option("focus", "2").ok();
    h.state_mut().set_option("pdf", "sample:3").ok();
    h.run();
    h.state_mut().queue(Sent::Engine(Command::ClosePane(read)));
    h.run_steps(10);
    h.state_mut().set_option("sidebar", "outline").ok();
    h.run_steps(120);
    let pane = h
        .state()
        .pane_rects()
        .first()
        .map(|(_, r)| *r)
        .expect("a pane");
    let window = h.ctx.content_rect();
    assert!(
        (pane.center().x - window.center().x).abs() > 20.0,
        "{pane:?}"
    );
    let id = egui::Id::new("read-aloud-bar");
    let bar = h.ctx.memory(|m| m.area_rect(id)).expect("player");
    let off = (bar.center().x - pane.center().x).abs();
    assert!(off < 2.0, "player {bar:?} off its pane {pane:?} by {off}");
}

#[test]
fn a_confirmation_grows_out_of_the_players_top_as_one_shape() {
    let mut h = reader_sized(12, egui::vec2(1400.0, 800.0));
    start(&mut h, ReadFrom::default());
    h.get_by_label("Pause").click();
    h.run_steps(30);
    h.state_mut().set_option("toast", "player:Speed_saved").ok();
    h.run_steps(30);
    let bar = h
        .ctx
        .memory(|m| m.area_rect(egui::Id::new("read-aloud-bar")))
        .expect("player");
    let tab = h
        .ctx
        .memory(|m| m.area_rect(egui::Id::new("toast-island")))
        .expect("the tab");
    assert!((tab.bottom() - bar.top()).abs() < 0.5, "{tab:?} on {bar:?}");
    assert!((tab.center().x - bar.center().x).abs() < 1.0);
    assert!(tab.width() < bar.width() - 40.0, "the curves fit beside it");
}
