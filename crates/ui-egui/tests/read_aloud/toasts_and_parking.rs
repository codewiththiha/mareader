//! Player toast confirmations, selection tuck, and edge parking.

use egui_kittest::kittest::Queryable as _;

use super::*;
use crate::common::Dials;

#[test]
fn a_long_player_confirmation_uses_the_regular_toast() {
    let mut h = reader(2);
    start(&mut h, ReadFrom::default());
    h.get_by_label("Pause").click();
    h.run_steps(30);
    let message = "This confirmation is much too long to fit above a compact player";
    h.state_mut()
        .set_option("toast", &format!("player:{message}"))
        .unwrap();
    h.run_steps(10);
    assert!(h.query_by_label(message).is_some());
    assert!(
        h.ctx
            .memory(|m| m.area_rect(egui::Id::unique("toasts")))
            .is_some()
    );
}

#[test]
fn changing_speed_sends_a_player_confirmation() {
    let mut h = reader(2);
    h.dial(|s| s.read_aloud.player_width = Some(650.0));
    start(&mut h, ReadFrom::default());
    h.get_by_label("Pause").click();
    h.run_steps(20);
    h.get_by_label("1×").click();
    h.run_steps(3);
    h.get_by_label("1.25×").click();
    h.run_steps(10);
    assert!(h.query_by_label("Speed 1.25×").is_some());
    assert!(
        h.ctx
            .memory(|m| m.area_rect(egui::Id::unique("toast-island")))
            .is_some()
    );
}

#[test]
fn player_makes_room_for_toasts_in_the_corner() {
    let mut h = reader(3);
    h.dial(|s| s.read_aloud.player_width = Some(720.0));
    start(&mut h, ReadFrom::default());
    h.run_steps(10);
    let bar = h
        .ctx
        .memory(|m| m.area_rect(egui::Id::unique("read-aloud-bar")))
        .unwrap();
    assert!(bar.width() > 500.0, "wide player: {bar:?}");
    h.state_mut().set_option("toast", "Saved").unwrap();
    h.run_steps(20);
    let with_toast = h
        .ctx
        .memory(|m| m.area_rect(egui::Id::unique("read-aloud-bar")))
        .unwrap();
    let toast = h.get_by_label("Saved").rect();
    assert!(
        !with_toast.intersects(toast),
        "the player makes room: {with_toast:?} vs {toast:?}"
    );
    assert!(
        with_toast.width() < bar.width(),
        "it narrows for the corner toast: {with_toast:?} vs {bar:?}"
    );
    h.state_mut().queue(Sent::Ui(UiCommand::ClearToasts));
    h.run_steps(30);
    let back = h
        .ctx
        .memory(|m| m.area_rect(egui::Id::unique("read-aloud-bar")))
        .unwrap();
    assert!(
        (back.width() - bar.width()).abs() < 2.0,
        "restored after toast: {back:?} vs {bar:?}"
    );
}

#[test]
fn player_tucks_below_the_selection_bar_and_comes_back_up() {
    use egui_kittest::kittest::Queryable as _;
    use mareader_engine::library::Action;
    use mareader_engine::library::{Pick, PickAction};

    let mut app = MareaderApp::default();
    app.set_option("workers", "0").ok();
    app.set_option("books", "1").ok();
    app.set_option("pdf", "sample:3").ok();
    app.set_option("set", "read_aloud.engine:\"silent\"").ok();
    let mut h = Harness::builder()
        .allow_missing_glyphs()
        .with_size(egui::vec2(900.0, 700.0))
        .with_step_dt(1.0 / 60.0)
        .with_max_steps(400)
        .build_eframe(|_| app);
    h.run_steps(3);
    h.run();
    start(&mut h, ReadFrom::default());
    let book = library(&h).books().next().unwrap().id;
    h.state_mut().queue(Sent::Ui(UiCommand::ShowLibrary));
    h.run_steps(40);
    let bar_rect = |h: &Harness<MareaderApp>| {
        h.ctx
            .memory(|m| m.area_rect(egui::Id::unique("read-aloud-bar")))
    };
    let low = bar_rect(&h).expect("the player's bar");
    h.state_mut()
        .queue(Sent::Engine(Command::Library(Action::Pick(
            PickAction::Only(vec![Pick::Book(book)]),
        ))));
    h.run_steps(40);
    let tucked = bar_rect(&h).expect("the player's bar");
    let visible = tucked.intersect(h.ctx.content_rect());
    assert!(
        tucked.top() >= low.top() + 20.0,
        "{tucked:?} should stay edged below {low:?}, never above"
    );
    assert!(
        (visible.height() - PEEK).abs() < 1.0,
        "tucked player should peek at the bottom edge: {visible:?}"
    );
    h.get_by_label("Done").click();
    h.run_steps(40);
    let back = bar_rect(&h).expect("the player's bar");
    assert!(
        (back.bottom() - low.bottom()).abs() < 2.0,
        "{back:?} should return to {low:?}"
    );
}

#[test]
fn the_players_first_conflict_uses_an_animated_tuck() {
    let mut h = reader(1);
    start(&mut h, ReadFrom::default());
    h.get_by_label("Pause").click();
    h.run_steps(300);
    let id = egui::Id::unique("read-aloud-bar");
    let home = h.ctx.memory(|m| m.area_rect(id)).expect("the player");
    h.dial(|s| {
        s.dictionary.window = window_at([home.left() - 100.0, home.top() - 120.0, 500.0, 240.0]);
    });
    let mut moving = None;
    for _ in 0..20 {
        h.run_steps(1);
        let rect = h.ctx.memory(|m| m.area_rect(id)).expect("the player");
        let visible = rect.intersect(h.ctx.content_rect());
        if visible.height() < home.height() - 1.0 {
            moving = Some(visible);
            break;
        }
    }
    let visible = moving.expect("the first tuck starts moving");
    assert!(
        visible.height() > PEEK + 2.0,
        "first tuck snapped: {visible:?}"
    );
}

#[test]
fn a_covered_player_in_tab_mode_keeps_a_play_button() {
    let mut h = reader(1);
    h.dial(|s| s.workspace.edge_parking = mareader_settings::EdgeParking::Tab);
    h.dial(|s| s.dictionary.window = window_at([260.0, 400.0, 380.0, 240.0]));
    h.run_steps(30);
    start(&mut h, ReadFrom::default());
    h.get_by_label("Pause").click();
    h.run_steps(360);
    let orb = h
        .ctx
        .memory(|m| m.area_rect(egui::Id::unique("read-aloud-orb")));
    assert!(orb.is_some(), "covered player has an orb");
    assert!(h.query_by_label("Play").is_some());
    h.get_by_label("Play").click();
    h.run_steps(3);
    assert!(h.query_by_label("Pause").is_some());
}

#[test]
fn the_edge_orb_animates_back_when_the_dictionary_closes() {
    let mut h = reader(1);
    h.dial(|s| s.workspace.edge_parking = mareader_settings::EdgeParking::Tab);
    h.dial(|s| s.dictionary.window = window_at([260.0, 400.0, 380.0, 240.0]));
    h.run_steps(30);
    start(&mut h, ReadFrom::default());
    h.get_by_label("Pause").click();
    h.run_steps(360);
    let orb_id = egui::Id::unique("read-aloud-orb");
    let from = h.ctx.memory(|m| m.area_rect(orb_id)).expect("edge orb");
    h.dial(|s| s.dictionary.window.open = false);
    h.run_steps(2);
    let moving = h
        .ctx
        .memory(|m| m.area_rect(orb_id))
        .expect("returning orb");
    assert!(
        moving.left() < from.left() - 1.0,
        "orb should move home: {from:?} to {moving:?}"
    );
    assert!(h.query_by_label("Play").is_some());
    h.run_steps(60);
    assert!(h.query_by_label("Play").is_some());
    let bar = h
        .ctx
        .memory(|m| m.area_rect(egui::Id::unique("read-aloud-bar")))
        .expect("restored bar");
    assert!(bar.width() > 160.0);
}

#[test]
fn the_player_peeks_as_its_shell_and_restores_on_click() {
    let mut h = reader(1);
    h.dial(|s| s.dictionary.window = window_at([260.0, 400.0, 380.0, 240.0]));
    h.run_steps(30);
    let dict_home = h.state().dict().window_rect().expect("dictionary window");

    start(&mut h, ReadFrom::default());
    h.get_by_label("Pause").click();
    h.run_steps(60);
    let id = egui::Id::unique("read-aloud-bar");
    let home = h.ctx.memory(|m| m.area_rect(id)).expect("the player");
    let bottom = h.ctx.content_rect().bottom();
    let aside = h.state().dict().window_rect().expect("dictionary steps up");
    assert!(
        aside.top() < dict_home.top(),
        "the dictionary steps up: {aside:?}"
    );
    assert!(
        aside.bottom() <= home.top(),
        "and stands clear of the player: {aside:?} vs {home:?}"
    );
    assert!(
        h.query_by_label("Play").is_some(),
        "the summoned player stays up"
    );

    h.run_steps(240);
    h.run_steps(60);
    let tucked = h.ctx.memory(|m| m.area_rect(id)).expect("the player peek");
    let visible = tucked.intersect(h.ctx.content_rect());
    assert_eq!(tucked.size(), home.size());
    assert!((visible.height() - PEEK).abs() < 1.0, "{visible:?}");
    assert!(
        (visible.bottom() - bottom).abs() < 2.0,
        "the shell reaches the bottom edge: {visible:?} vs {bottom}"
    );
    assert!(
        h.query_by_label("Pause").is_some() || h.query_by_label("Play").is_some(),
        "parked player keeps its labels and controls visible"
    );
    assert!(h.query_by_label("Show the read-aloud player").is_some());

    let edge = egui::pos2(tucked.center().x, tucked.top() + PEEK * 0.5);
    pointer(&mut h, edge, None);
    h.run_steps(20);
    let lifted = h
        .ctx
        .memory(|m| m.area_rect(id))
        .expect("the lifted player");
    let lifted_peek = lifted.intersect(h.ctx.content_rect());
    assert!(lifted_peek.height() > PEEK + 5.0, "{lifted_peek:?}");
    pointer(&mut h, egui::pos2(30.0, 30.0), None);
    h.run_steps(20);
    let settled = h
        .ctx
        .memory(|m| m.area_rect(id))
        .expect("the settled player");
    let settled_peek = settled.intersect(h.ctx.content_rect());
    assert!(
        (settled_peek.height() - PEEK).abs() < 1.0,
        "{settled_peek:?}"
    );

    let edge = egui::pos2(settled.center().x, settled.top() + PEEK * 0.5);
    pointer(&mut h, edge, None);
    pointer(&mut h, edge, Some(true));
    pointer(&mut h, edge, Some(false));
    h.run_steps(60);

    let restored = h.ctx.memory(|m| m.area_rect(id)).expect("restored player");
    assert!(
        (restored.bottom() - home.bottom()).abs() < 2.0,
        "{restored:?}"
    );
    assert!(
        h.query_by_label("Play").is_some(),
        "controls return after reveal"
    );
    let dict = h.state().dict().window_rect().expect("dictionary window");
    assert!(
        dict.bottom() <= restored.top() && dict.top() < dict_home.top(),
        "the dictionary moves up, clear of the player: {dict:?} vs {restored:?}"
    );
    h.run_steps(240);
    assert!(
        h.query_by_label("Play").is_some(),
        "manual reveal stays open"
    );
    let dict = h
        .state()
        .dict()
        .window_rect()
        .expect("dictionary stays aside");
    let player = h.ctx.memory(|m| m.area_rect(id)).expect("the player");
    assert!(
        dict.bottom() <= player.top() && dict.top() < dict_home.top(),
        "it stays clear past the grace period: {dict:?} vs {player:?}"
    );
    let at = egui::pos2(dict.left() + 100.0, dict.top() + 20.0);
    pointer(&mut h, at, None);
    pointer(&mut h, at, Some(true));
    pointer(&mut h, at, Some(false));
    h.run_steps(60);
    assert!(
        h.query_by_label("Show the read-aloud player").is_some(),
        "using the dictionary returns priority to it"
    );
}

#[test]
fn the_last_used_float_keeps_priority_and_shrinks_the_dictionary() {
    use mareader_settings::Player;

    let mut h = reader(1);
    start(&mut h, ReadFrom::default());
    h.get_by_label("Pause").click();
    h.run_steps(300);
    assert!(h.query_by_label("Expand player").is_some());
    let id = egui::Id::unique("read-aloud-bar");
    let compact = h.ctx.memory(|m| m.area_rect(id)).expect("compact player");
    let room_top = h.ctx.content_rect().top() + mareader_ui_egui::theme::TITLE_BAR_H + 12.0;
    let height = 420.0_f32.min(compact.top() - room_top - 16.0);
    assert!(height > 240.0, "not enough room for the test: {height}");
    let top = compact.top() - height - 4.0;
    h.dial(|s| s.dictionary.window = window_at([150.0, top, 600.0, height]));
    h.run_steps(30);
    let home = h.state().dict().window_rect().expect("dictionary home");
    assert!(!home.intersects(compact), "compact player fits: {home:?}");

    h.get_by_label("Expand player").click();
    h.run_steps(30);
    h.dial(|s| s.read_aloud.player = Player::Full);
    h.run_steps(60);
    assert!(h.query_by_label("Collapse player").is_some());
    let full = h.ctx.memory(|m| m.area_rect(id)).expect("full player");
    assert!(
        home.intersects(full),
        "full player needs room: {home:?} vs {full:?}"
    );
    let aside = h
        .state()
        .dict()
        .window_rect()
        .expect("dictionary steps clear");
    assert!(aside.height() < 240.0, "it shortens to fit: {aside:?}");
    assert!(!aside.intersects(full), "{aside:?} vs {full:?}");

    let at = egui::pos2(aside.left() + 100.0, aside.top() + 20.0);
    pointer(&mut h, at, None);
    pointer(&mut h, at, Some(true));
    pointer(&mut h, at, Some(false));
    h.run_steps(60);
    assert!(
        h.query_by_label("Show the read-aloud player").is_some(),
        "using the dictionary returns priority to it"
    );
    let tucked = h.ctx.memory(|m| m.area_rect(id)).expect("parked player");
    let visible = tucked.intersect(h.ctx.content_rect());
    assert!((visible.height() - PEEK).abs() < 1.0, "{visible:?}");
}

#[test]
fn a_remembered_skip_belongs_to_one_book_and_can_be_undone() {
    use mareader_engine::documents::OpenRequest;
    let dir = tempfile::tempdir().expect("temporary library");
    let (mut h, kept_path) = epub_from_file(dir.path());
    h.dial(|s| s.read_aloud.skips.tables.on = true);
    h.dial(|s| s.read_aloud.skips.tables.ask = true);
    let at = first_table(&h).expect("the sample has a table");
    let from = ReadFrom {
        anchor: None,
        at: Some(Spot {
            page: at.page.saturating_sub(1),
            char: 0,
        }),
        until: None,
    };
    start(&mut h, from);
    step_until(&mut h, |h| h.query_by_label("Read the table").is_some());
    h.run_steps(20);
    let remember = "Always skip tables in this book";
    h.get_by_label(remember).click();
    h.run_steps(2);
    h.get_by_label("Skip the table").click();
    let past =
        |h: &Harness<'static, MareaderApp>| !lit_in_table(h) && lit(h).is_some_and(|(s, _)| s > at);
    step_until(&mut h, past);
    h.run_steps(30);
    assert_eq!(h.state().settings().read_aloud.book_skips.len(), 1);

    h.get_by_label("Stop reading aloud").click();
    h.run_steps(5);
    let other_path = dir.path().join("Other.epub");
    let other_bytes = mareader_epub::sample::epub(8, "Other");
    std::fs::write(&other_path, other_bytes).expect("a second sample file");
    let pane = h.state().active_pane();
    h.state_mut().queue(Sent::Engine(Command::Open(OpenRequest {
        pane: Some(pane),
        ..OpenRequest::path(other_path)
    })));
    step_until(&mut h, |h| {
        let docs = h.state().documents();
        docs.path(pane).is_some_and(|p| p.ends_with("Other.epub"))
            && docs.page_count(pane).is_some_and(|n| n > 4)
    });
    start(&mut h, from);
    step_until(&mut h, |h| h.query_by_label("Read the table").is_some());
    assert!(
        h.query_by_label("Read the table").is_some(),
        "another book is unaffected"
    );
    h.get_by_label("Stop reading aloud").click();
    h.run_steps(5);

    h.state_mut().queue(Sent::Engine(Command::Open(OpenRequest {
        pane: Some(pane),
        ..OpenRequest::path(kept_path)
    })));
    step_until(&mut h, |h| {
        let docs = h.state().documents();
        docs.path(pane).is_some_and(|p| p.ends_with("Kept.epub"))
    });
    start(&mut h, from);
    let asked = std::cell::Cell::new(false);
    step_until(&mut h, |h| {
        asked.set(asked.get() || h.query_by_label("Read the table").is_some());
        past(h)
    });
    assert!(!asked.get(), "remembered book skips without asking");
    h.get_by_label("Read-aloud options").click();
    h.run_steps(3);
    h.get_by_label("Skip tables").click();
    h.run_steps(3);
    assert!(h.state().settings().read_aloud.book_skips.is_empty());
}
