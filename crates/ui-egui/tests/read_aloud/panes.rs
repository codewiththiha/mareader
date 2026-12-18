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
    let id = egui::Id::unique("read-aloud-bar");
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
        .memory(|m| m.area_rect(egui::Id::unique("read-aloud-bar")))
        .expect("player");
    let tab = h
        .ctx
        .memory(|m| m.area_rect(egui::Id::unique("toast-island")))
        .expect("the tab");
    assert!((tab.bottom() - bar.top()).abs() < 0.5, "{tab:?} on {bar:?}");
    assert!((tab.center().x - bar.center().x).abs() < 1.0);
    assert!(tab.width() < bar.width() - 40.0, "the curves fit beside it");
}

#[test]
fn with_its_book_closed_the_player_adopts_its_resting_panes_look() {
    use egui_kittest::Harness;
    use mareader_ui_egui::MareaderApp;
    use mareader_ui_egui::theme::Tokens;
    let mut app = MareaderApp::default();
    for (key, value) in [
        ("workers", "0"),
        ("pdf", "sample:3"),
        ("panes", "2"),
        ("independent", "true"),
        ("set", "read_aloud.engine:\"silent\""),
    ] {
        app.set_option(key, value).ok();
    }
    let mut h = Harness::builder()
        .allow_missing_glyphs()
        .with_size(egui::vec2(1200.0, 700.0))
        .with_step_dt(1.0 / 60.0)
        .with_max_steps(400)
        .build_eframe(|_| app);
    h.run_steps(3);
    let window = Tokens::new(&h.state().settings().appearance);
    let own = |h: &Harness<'static, MareaderApp>, p| Tokens::new(&h.state().look(p));
    let panes = h.state().panes();
    let custom = (panes.iter().copied())
        .find(|&p| own(&h, p) != window)
        .expect("a pane with its own look");
    let first = (panes.iter().copied())
        .find(|&p| p != custom)
        .expect("the other pane");
    h.state_mut().queue(Sent::Engine(Command::FocusPane(first)));
    h.run_steps(2);
    start(&mut h, ReadFrom::default());
    h.run_steps(30);
    assert_eq!(h.state().read_aloud().colours(), Some(own(&h, first)));
    h.state_mut().queue(Sent::Engine(Command::ClosePane(first)));
    h.run_steps(30);
    assert_eq!(h.state().active_pane(), custom);
    assert_eq!(
        h.state().read_aloud().colours(),
        Some(own(&h, custom)),
        "the player wears the independent look of the pane it now rests on"
    );
}

#[test]
fn the_player_rests_until_the_page_bar_shows() {
    let mut h = reader_sized(12, egui::vec2(1200.0, 800.0));
    start(&mut h, ReadFrom::default());
    h.get_by_label("Pause").click();
    h.run_steps(60);
    let id = egui::Id::unique("read-aloud-bar");
    let rest = h.ctx.memory(|m| m.area_rect(id)).expect("the player");
    let pane = h
        .state()
        .pane_rects()
        .first()
        .map(|(_, r)| *r)
        .expect("a pane");
    let foot = egui::pos2(pane.left() + 40.0, pane.bottom() - 4.0);
    assert!(
        !rest.contains(foot),
        "the pane's foot is clear of the resting player: {foot:?} vs {rest:?}"
    );

    h.hover_at(foot);
    h.run_steps(30);
    let lifted = h
        .ctx
        .memory(|m| m.area_rect(id))
        .expect("the lifted player");
    assert!(
        rest.top() - lifted.top() > 20.0,
        "the bar takes the foot, so the player rises: {rest:?} to {lifted:?}"
    );

    h.hover_at(egui::pos2(pane.center().x, pane.center().y));
    h.run_steps(60);
    let settled = h
        .ctx
        .memory(|m| m.area_rect(id))
        .expect("the settled player");
    assert!(
        (settled.top() - rest.top()).abs() < 1.0,
        "and settles back once the bar goes: {settled:?} vs {rest:?}"
    );
}
